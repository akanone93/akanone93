// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Steps 6 to 8 of the decision, with what the guard has counted: is the confirmation unused, does
//! the account belong to the payer, is its money proven, and is everything within the caps?

use std::collections::BTreeMap;

use proofs::{Currency, Exit, Hash, Instant, LedgerAccountId, Owner, ServiceLevel, Word as _};

use super::Backed;
use super::caps::Limit;
use super::caps::{self, Bucket, Mood, Reached, Window};
use super::order::Order;
use super::stops::Stops;
use crate::home::{Home, UsedStatement};
use crate::policy::{Policy, PolicyContent};
use crate::refusal::GuardError;
use crate::table::Mode;
use crate::time::{SECOND, after};

/// How far the clocks of guard and watch may be apart.
const CLOCKS_APART: u64 = 2 * SECOND;

/// A permit that was given before for the same movement or item.
#[derive(Clone)]
pub struct Attempt {
    /// Hash of its instruction.
    pub instruction: Hash,
    /// Hash of the signed permit; nothing if it was never signed.
    pub permit: Option<Hash>,
    /// It was a posting in the bank's own system.
    pub posting: bool,
    /// When the permit ends.
    pub expires: Instant,
    /// What leaves, in the smallest unit.
    pub amount: u64,
    /// Its currency.
    pub currency: String,
    /// The charges.
    pub charges: u64,
    /// Hash of what was confirmed.
    pub evidence: Option<Hash>,
    /// A later attempt has already proven that this one was not executed.
    pub dead: bool,
}

/// The last word of the watch about an account.
#[derive(Clone)]
pub struct Cover {
    /// The ledger account that it speaks of.
    pub account: LedgerAccountId,
    /// Whose money it is.
    pub owner: Owner,
    /// The currency of the account.
    pub currency: Currency,
    /// Proven available amount.
    pub available: u64,
    /// The sum of the permits, with charges, that the amount does not contain yet.
    pub outstanding: u64,
    /// Number of the statement.
    pub batch: u64,
}

/// The last cover statement of the watch.
#[derive(Clone, Copy)]
pub struct Heard {
    /// When the watch has signed it.
    pub at: Instant,
    /// When it came, by the clock of the instance that received it.
    pub received: Instant,
}

/// What of a confirmation was used before.
#[derive(Clone)]
pub struct UsedBefore {
    /// Hash of what was confirmed.
    pub hash: Hash,
    /// Sum of the uses.
    pub amount: u64,
    /// Number of the uses.
    pub count: u32,
    /// The movement or item for which each part was used.
    pub items: BTreeMap<String, String>,
}

/// What the guard has counted and stored, read while no other instance can change it.
#[derive(Clone, Default)]
pub struct Books {
    /// Time of the last answer. Time never goes back.
    pub last: Option<Instant>,
    /// The last statement of the watch.
    pub heard: Option<Heard>,
    /// Request key or ID was used with another instruction.
    pub taken: bool,
    /// Statements that were used before: hash, and the movement or item it was for.
    pub statements: BTreeMap<(String, String), ([u8; 32], String)>,
    /// Permits given before for this movement or item.
    pub attempts: Vec<Attempt>,
    /// What is used of each consent, by its reference.
    pub uses: BTreeMap<String, UsedBefore>,
    /// Cover of the account of the instruction.
    pub cover: Option<Cover>,
    /// The allowance of the owner for this day was used.
    pub allowance_used: bool,
    /// Counters of the caps.
    pub buckets: Vec<Bucket>,
    /// This payer has paid to this destination before.
    pub paid_before: bool,
    /// The connector of each earlier attempt, by the hash of its instruction.
    pub tried: BTreeMap<[u8; 32], String>,
    /// What permits under a hold have taken, by part of a movement.
    pub held_before: BTreeMap<String, u64>,
}

/// What is written with the permit.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Grant {
    /// Charges that are written with the permit.
    pub charges: u64,
    /// How much of the allowance is used.
    pub allowance: u64,
    /// The cover statement that counted.
    pub cover_batch: u64,
    /// The amount counts for the person now, and not with an earlier instruction.
    pub counts: bool,
    /// The payer is in a quiet period.
    pub quiet: bool,
    /// The counters to which the permit is added: its amount and one in number.
    pub counted_under: Vec<(String, Window)>,
    /// What those counters must not exceed with it.
    pub limits: Vec<Limit>,
    /// Connected mode: what the bank has reserved.
    pub held: Option<u64>,
}

/// A refusal, with the cap where one was reached.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Refused {
    /// The code.
    pub error: GuardError,
    /// The cap that is reached.
    pub cap: Option<Reached>,
}

impl From<GuardError> for Refused {
    fn from(error: GuardError) -> Self {
        Self { error, cap: None }
    }
}

/// The parts of the decision that steps 2 to 5 have made.
#[derive(Clone, Copy)]
pub(crate) struct Case<'a> {
    pub(crate) home: &'a Home,
    pub(crate) order: &'a Order,
    pub(crate) backed: &'a Backed,
    pub(crate) statements: &'a [UsedStatement],
    pub(crate) stops: &'a Stops,
    pub(crate) policy: &'a Policy,
}

/// Decides. The books must be those of this moment: whoever calls holds the lock of the chain.
pub(crate) fn settle(case: Case<'_>, books: &Books, now: Instant) -> Result<Grant, Refused> {
    let Case { order, backed, .. } = case;
    clock_is_right(books, now)?;
    if books.taken || now >= order.not_after {
        return Err(GuardError::InstructionInvalid.into());
    }
    let part = backed.part(order);
    statements_are_new(case.statements, books, &part)?;
    let before = attempts(order, backed, books, now)?;
    unused(backed, books, &part)?;
    let charges = before.map_or(backed.charges, |first| first.charges);
    let content = &case.policy.content;
    let silent = silence(books, now);
    let level = if silent.is_none_or(|time| time > content.watch_silence_stop)
        && !ServiceLevel::Safe.is_wider_than(case.stops.level)
    {
        ServiceLevel::Safe
    } else {
        case.stops.level
    };
    let safe = level == ServiceLevel::Safe;
    let (batch, allowance) = covered(order, backed, books, content, charges)?;
    if safe && !books.paid_before {
        return Err(GuardError::Stopped.into());
    }
    let mood = Mood {
        now,
        day_begins: case.home.day_begins(),
        reduced: safe
            || silent.is_none_or(|time| time > content.watch_silence)
            || case.stops.tightens(order, now),
        safe,
        // In connected mode all instructions of one movement count once (`GRD-026`).
        counted: backed.second || (case.home.mode == Mode::Connected && !books.attempts.is_empty()),
    };
    let (counted_under, limits) = caps::check(order, backed, content, &books.buckets, mood)
        .map_err(|cap| Refused {
            error: GuardError::CapReached { again: cap.again },
            cap: Some(cap),
        })?;
    Ok(Grant {
        charges,
        allowance,
        cover_batch: batch,
        counts: !mood.counted,
        quiet: backed.quiet_until.is_some_and(|until| now < until),
        counted_under,
        limits,
        held: backed.held,
    })
}

/// How long the watch has said nothing; nothing if it never has.
fn silence(books: &Books, now: Instant) -> Option<u64> {
    let heard = books.heard?;
    Some(now.as_millis().saturating_sub(heard.at.as_millis()))
}

fn clock_is_right(books: &Books, now: Instant) -> Result<(), GuardError> {
    let back = books.last.is_some_and(|last| now < last);
    let apart = books.heard.is_some_and(|heard| {
        after(now, CLOCKS_APART) < heard.at || heard.received > after(heard.at, CLOCKS_APART)
    });
    if back || apart {
        return Err(GuardError::GuardUnavailable);
    }
    Ok(())
}

fn statements_are_new(
    statements: &[UsedStatement],
    books: &Books,
    part: &str,
) -> Result<(), GuardError> {
    for one in statements {
        let name = (one.issuer.clone(), one.id.clone());
        let Some((hash, other)) = books.statements.get(&name) else {
            continue;
        };
        // One ID with two contents: the part that signs is not to be believed.
        if *hash != one.hash {
            return Err(GuardError::EvidenceInvalid);
        }
        if !one.shared && other != part {
            return Err(GuardError::AlreadyUsed);
        }
    }
    Ok(())
}

/// A movement leaves once. Another permit needs the proof that the first is dead; only the posting
/// to the collecting wallet follows a payment outside, with the same confirmation and amount.
fn attempts<'b>(
    order: &Order,
    backed: &Backed,
    books: &'b Books,
    now: Instant,
) -> Result<Option<&'b Attempt>, GuardError> {
    let posting = order.exit == Exit::Wallet;
    let same = |other: &Attempt| {
        other.amount == backed.leaves.minor_units()
            && other.currency == backed.leaves.currency().write()
            && other.evidence == backed.evidence
    };
    // Only the connector of an attempt can say that it is dead.
    let died = |other: &Attempt| {
        other.permit.is_some_and(|permit| {
            backed
                .dead
                .as_ref()
                .is_some_and(|(instruction, ended, by)| {
                    *instruction == other.instruction
                        && *ended == permit
                        && books.tried.get(other.instruction.as_bytes()) == Some(by)
                })
        })
    };
    for other in &books.attempts {
        if other.posting != posting {
            if backed.second && same(other) {
                continue;
            }
            return Err(GuardError::AlreadyUsed);
        }
        let proven = other.dead || (other.expires <= now && died(other));
        if !proven || !same(other) {
            return Err(GuardError::AlreadyUsed);
        }
    }
    // Nothing follows a payment outside that is proven dead.
    let first = books
        .attempts
        .iter()
        .find(|other| !other.posting && !other.dead && !died(other));
    if backed.second && first.is_none() {
        return Err(GuardError::AlreadyUsed);
    }
    Ok(first.or_else(|| books.attempts.first()))
}

fn unused(backed: &Backed, books: &Books, part: &str) -> Result<(), GuardError> {
    for one in &backed.uses {
        let Some(before) = books.uses.get(&one.reference) else {
            let within = one
                .most_amount
                .is_none_or(|most| backed.leaves.minor_units() <= most);
            if within {
                continue;
            }
            return Err(GuardError::AlreadyUsed);
        };
        let mut items = one.items.iter().map(|item| before.items.get(item));
        // An attempt that is repeated uses the same part again and adds nothing.
        if !books.attempts.is_empty()
            && items
                .clone()
                .all(|item| item.is_some_and(|other| other == part))
            && before.hash == one.hash
        {
            continue;
        }
        let amount = before.amount.checked_add(backed.leaves.minor_units());
        let count = before.count.checked_add(1);
        let within = one
            .most_amount
            .is_none_or(|most| amount.is_some_and(|amount| amount <= most))
            && one
                .most_count
                .is_none_or(|most| count.is_some_and(|count| count <= most));
        if before.hash != one.hash || items.any(|item| item.is_some()) || !within {
            return Err(GuardError::AlreadyUsed);
        }
    }
    Ok(())
}

/// The number of the cover batch that counted, and how much of the allowance is needed.
fn covered(
    order: &Order,
    backed: &Backed,
    books: &Books,
    content: &PolicyContent,
    charges: u64,
) -> Result<(u64, u64), GuardError> {
    let not = GuardError::NotCovered;
    let cover = books.cover.as_ref().ok_or(not)?;
    if cover.owner != order.payer {
        return Err(GuardError::NotOwner);
    }
    if cover.account != order.from || cover.currency != *backed.leaves.currency() {
        return Err(not);
    }
    let amount = backed.leaves.minor_units();
    let needed = amount.checked_add(charges).ok_or(not)?;
    if let Some(held) = backed.held {
        // One hold covers all parts of its movement together.
        let (part, items) = (backed.part(order), format!("{}#", order.movement));
        let others = books.held_before.iter().filter(|(other, _)| {
            **other != part && (**other == order.movement || other.starts_with(&items))
        });
        let taken = others
            .map(|(_, taken)| *taken)
            .try_fold(needed, u64::checked_add);
        return match taken {
            Some(all) if all <= held => Ok((cover.batch, 0)),
            _ => Err(not),
        };
    }
    let all = cover.outstanding.checked_add(needed).ok_or(not)?;
    let beyond = all.saturating_sub(cover.available);
    if beyond == 0 {
        return Ok((cover.batch, 0));
    }
    let currency = backed.leaves.currency();
    let allowance = PolicyContent::amount_of(&content.cover_allowance, currency).unwrap_or(0);
    if order.party().is_some() && !books.allowance_used && beyond <= allowance {
        return Ok((cover.batch, beyond));
    }
    Err(not)
}
