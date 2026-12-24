// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Steps 6 to 8 of the decision, with what the guard has counted: is the confirmation unused, does
//! the account belong to the payer, is its money proven, and is everything within the caps?

use std::collections::BTreeMap;

use proofs::{Currency, Exit, Hash, Instant, LedgerAccountId, Owner, ServiceLevel, Word as _};

use super::Backed;
use super::caps::{self, Bucket, Mood, Reached};
use super::order::Order;
use super::stops::Stops;
use crate::home::{Home, UsedStatement};
use crate::policy::{Policy, PolicyContent};
use crate::refusal::GuardError;
use crate::time::{SECOND, after};

/// How far the clocks of guard and watch may be apart.
const CLOCKS_APART: u64 = 2 * SECOND;

/// A permit that was given before for the same movement or item.
#[derive(Clone)]
pub(crate) struct Attempt {
    pub(crate) instruction: Hash,
    /// Hash of the signed permit; nothing if it was never signed.
    pub(crate) permit: Option<Hash>,
    /// It was a posting in the bank's own system.
    pub(crate) posting: bool,
    pub(crate) expires: Instant,
    pub(crate) amount: u64,
    pub(crate) currency: String,
    pub(crate) charges: u64,
    pub(crate) evidence: Option<Hash>,
    /// A later attempt has already proven that this one was not executed.
    pub(crate) dead: bool,
}

/// The last word of the watch about an account.
#[derive(Clone)]
pub(crate) struct Cover {
    /// The ledger account that it speaks of.
    pub(crate) account: LedgerAccountId,
    pub(crate) owner: Owner,
    /// Nothing where the statement names none: then nothing is covered.
    pub(crate) currency: Option<Currency>,
    pub(crate) available: u64,
    /// The sum of the permits, with charges, that the amount does not contain yet.
    pub(crate) outstanding: u64,
    pub(crate) batch: u64,
}

/// The last cover statement of the watch.
#[derive(Clone, Copy)]
pub(crate) struct Heard {
    /// When the watch has signed it.
    pub(crate) at: Instant,
    /// When it came, by the clock of the instance that received it.
    pub(crate) received: Instant,
}

/// What of a confirmation was used before.
#[derive(Clone)]
pub(crate) struct UsedBefore {
    pub(crate) hash: Hash,
    pub(crate) amount: u64,
    pub(crate) count: u32,
    /// The movement or item for which each part was used.
    pub(crate) items: BTreeMap<String, String>,
}

/// What the guard has counted and stored, read while no other instance can change it.
#[derive(Clone, Default)]
pub(crate) struct Books {
    /// Time of the last answer. Time never goes back.
    pub(crate) last: Option<Instant>,
    pub(crate) heard: Option<Heard>,
    /// Request key or ID was used with another instruction.
    pub(crate) taken: bool,
    /// Statements that were used before: hash, and the movement or item it was for.
    pub(crate) statements: BTreeMap<(String, String), ([u8; 32], String)>,
    pub(crate) attempts: Vec<Attempt>,
    pub(crate) uses: BTreeMap<String, UsedBefore>,
    pub(crate) cover: Option<Cover>,
    /// The allowance of the owner for this day was used.
    pub(crate) allowance_used: bool,
    pub(crate) buckets: Vec<Bucket>,
    /// This payer has paid to this destination before.
    pub(crate) paid_before: bool,
}

/// What is written with the permit.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Grant {
    pub(crate) charges: u64,
    /// How much of the allowance is used.
    pub(crate) allowance: u64,
    pub(crate) cover_batch: u64,
    /// The amount counts for the person now, and not with an earlier instruction.
    pub(crate) counts: bool,
    pub(crate) quiet: bool,
}

/// A refusal, with the cap where one was reached.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Refused {
    pub(crate) error: GuardError,
    pub(crate) cap: Option<Reached>,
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
        counted: backed.second,
    };
    caps::check(order, backed, content, &books.buckets, mood).map_err(|cap| Refused {
        error: GuardError::CapReached { again: cap.again },
        cap: Some(cap),
    })?;
    Ok(Grant {
        charges,
        allowance,
        cover_batch: batch,
        counts: !mood.counted,
        quiet: backed.quiet_until.is_some_and(|until| now < until),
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
        match books.statements.get(&name) {
            None => {}
            // One ID with two contents: the part that signs is not to be believed.
            Some((hash, _)) if *hash != one.hash => return Err(GuardError::EvidenceInvalid),
            Some((_, other)) if !one.shared && other != part => {
                return Err(GuardError::AlreadyUsed);
            }
            Some(_) => {}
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
    for other in &books.attempts {
        if other.posting != posting {
            if backed.second && same(other) {
                continue;
            }
            return Err(GuardError::AlreadyUsed);
        }
        let proven = other.dead
            || (other.expires <= now
                && other.permit.is_some()
                && backed.dead == other.permit.map(|permit| (other.instruction, permit)));
        if !proven || !same(other) {
            return Err(GuardError::AlreadyUsed);
        }
    }
    // Nothing follows a payment outside that is proven dead.
    let first = books.attempts.iter().find(|other| {
        !other.posting
            && !other.dead
            && backed.dead != other.permit.map(|permit| (other.instruction, permit))
    });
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
    if cover.account != order.from || cover.currency.as_ref() != Some(backed.leaves.currency()) {
        return Err(not);
    }
    let amount = backed.leaves.minor_units();
    let needed = amount.checked_add(charges).ok_or(not)?;
    if let Some(held) = backed.held {
        return if needed <= held {
            Ok((cover.batch, 0))
        } else {
            Err(not)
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
