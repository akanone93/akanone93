// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The typed function of `trust` for `movement` (`TRS-032`, `TRS-035`, ADR W-0022): whether a
//! payment waits for a trusted person, and the one confirmation of it. `movement` keeps the
//! payment waiting and lets it expire; `identity` compares the content of the confirmation
//! when `movement` authorises it.

use core::fmt;
use core::time::Duration;

use kit_contract::{PersonalNote, Principal, Refusal};
use kit_db::{At, Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{ApprovalId, Instant, MovementId, PartyId};
use kit_money::Money;

use crate::asked::note_name;
use crate::fault::Fault;
use crate::lift::confirmed;
use crate::module::{TrustModule, party_of, row};
use crate::ports::Ports;
use crate::queries::{
    BeginWait, ConfirmWait, DeclinedLately, PaymentWait, Relations, StopRow, UseApproval,
};
use crate::secrets::Keys;
use crate::stop::hold;
use crate::view::stop;
use crate::{TrustAlso, TrustError, TrustStopState};

const RULE: &str = "trust.TrustedRule";
const CONFIRM: &str = "trust.ConfirmPayment";

/// A payment as `movement` is about to authorise it.
#[derive(Clone)]
pub struct Payment {
    /// Who pays.
    pub payer: PartyId,
    /// The person who submits it, who is never the trusted person of it.
    pub submitted_by: PartyId,
    /// The movement.
    pub movement: MovementId,
    /// What leaves.
    pub amount: Money,
    /// The payee as `movement` names it; only its hash is kept.
    pub payee: String,
    /// The kinds of §2.3 that this payment is of.
    pub also: Vec<TrustAlso>,
}

impl fmt::Debug for Payment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Payment")
            .field("movement", &self.movement)
            .finish_non_exhaustive()
    }
}

/// What a payment needs from a trusted person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrustedRule {
    /// No trusted person is concerned.
    Free,
    /// One of these confirms until this time; after it the payment expires.
    Waits {
        /// Who may confirm.
        trusted: Vec<PartyId>,
        /// The end of the waiting.
        until: Instant,
    },
    /// A trusted person has confirmed exactly this payment.
    Confirmed {
        /// Who.
        by: PartyId,
    },
    /// The trusted person resigned and nobody replaced the scope: the payer confirms with
    /// `approve+` and the payment waits this long (`TRS-035`).
    Held {
        /// `trust.liftWait`.
        wait: Duration,
    },
    /// Nobody confirmed in time.
    Expired,
    /// A trusted person said no: the payer reads who and the note (`TRS-034`).
    Declined {
        /// Who.
        by: PartyId,
        /// What the trusted person wrote.
        note: Option<PersonalNote>,
    },
}

/// A relation of the payer that concerns this payment.
pub(crate) struct Concerned {
    relation: RowId,
    pub(crate) trusted: RowId,
    pub(crate) live: bool,
}

/// The relations whose scope the payment is in. An amount in another currency is in it.
pub(crate) async fn concerned(
    tx: &mut Tx<'_>,
    payment: &Payment,
    hashed: &[u8],
) -> Result<Vec<Concerned>, Fault> {
    let payer = row(payment.payer.to_bytes());
    // A refusal within a day: the next payment to this payee is confirmed again.
    let lately = tx.optional::<DeclinedLately>((payer, hashed)).await?;
    let again = lately.is_some_and(|d| d.0);
    let rows = tx.all::<Relations>((payer,)).await?;
    let found = rows.into_iter().filter_map(|found| {
        let (relation, _, trusted, above, currency, also, state, _, held, ..) = found;
        let inside = again
            || currency != payment.amount.currency().code()
            || payment.amount.minor_units() >= above
            || payment
                .also
                .iter()
                .any(|k| also.iter().any(|a| a == k.code()));
        let live = state == "active" || state == "leaving";
        (inside && (live || held)).then_some(Concerned {
            relation,
            trusted,
            live,
        })
    });
    Ok(found.collect())
}

/// What is stored of a payment that waits.
pub(crate) struct Waiting {
    pub(crate) declined: Option<(RowId, Option<Vec<u8>>)>,
    until: At,
    in_time: bool,
    confirmed: Option<(RowId, RowId, RowId)>,
}

/// The stored wait of this movement; another payer, amount, payee or kind is refused.
pub(crate) async fn waiting(
    tx: &mut Tx<'_>,
    payment: &Payment,
    content: &[u8],
) -> Result<Option<Waiting>, Fault> {
    let movement = row(payment.movement.to_bytes());
    let Some(found) = tx.optional::<PaymentWait>((movement,)).await? else {
        return Ok(None);
    };
    let (party, stored, until, in_time, by, relation, approval, declined, note) = found;
    if party != row(payment.payer.to_bytes()) || stored != content {
        return Err(Fault::General(GeneralError::ChangedMeanwhile));
    }
    Ok(Some(Waiting {
        declined: declined.map(|by| (by, note)),
        until,
        in_time,
        confirmed: by.zip(relation).zip(approval).map(|((b, r), a)| (b, r, a)),
    }))
}

/// The rule of a payment, and the start of its waiting where one is needed.
async fn rule(
    tx: &mut Tx<'_>,
    payment: &Payment,
    (content, payee): (&[u8], &[u8]),
    (answer_time, held_wait): (Duration, Duration),
    keys: &Keys,
) -> Result<TrustedRule, Fault> {
    hold(tx, row(payment.payer.to_bytes())).await?;
    let found = waiting(tx, payment, content).await?;
    if let Some((by, note)) = found.as_ref().and_then(|f| f.declined.as_ref()) {
        let about = note_name(payment.movement);
        let note = note
            .as_ref()
            .map(|sealed| {
                let text = keys.open(&about, sealed).ok_or(Fault::Damaged("note"))?;
                PersonalNote::parse(text).map_err(|_| Fault::Damaged("note"))
            })
            .transpose()?;
        return Ok(TrustedRule::Declined {
            by: party_of(*by)?,
            note,
        });
    }
    let relations = concerned(tx, payment, payee).await?;
    let held = TrustedRule::Held { wait: held_wait };
    match found.as_ref().map(|f| (f.confirmed, f.in_time)) {
        Some((Some((by, relation, _)), _)) => {
            // A confirmation counts while its relation lives.
            let stands = relations.iter().any(|r| r.live && r.relation == relation);
            return Ok(if stands {
                TrustedRule::Confirmed { by: party_of(by)? }
            } else {
                held
            });
        }
        Some((None, false)) => return Ok(TrustedRule::Expired),
        _ => {}
    }
    let trusted = relations.iter().filter(|r| r.live);
    let trusted: Vec<PartyId> = trusted
        .map(|r| party_of(r.trusted))
        .collect::<Result<_, _>>()?;
    if trusted.is_empty() {
        return Ok(if relations.is_empty() {
            TrustedRule::Free
        } else {
            held
        });
    }
    let until = if let Some(found) = found {
        found.until
    } else {
        let seconds = i64::try_from(answer_time.as_secs()).map_err(|_| Fault::Damaged("wait"))?;
        let params = (
            row(payment.movement.to_bytes()),
            row(payment.payer.to_bytes()),
            content,
            seconds,
            payee,
        );
        let begun = tx.optional::<BeginWait>(params).await?;
        begun.ok_or(Fault::Damaged("wait"))?.0
    };
    Ok(TrustedRule::Waits {
        trusted,
        until: until.0,
    })
}

/// Stores the confirmation, once.
async fn confirm(
    tx: &mut Tx<'_>,
    payment: &Payment,
    (content, payee): (&[u8], &[u8]),
    confirmer: PartyId,
    approval: ApprovalId,
) -> Result<(), Fault> {
    hold(tx, row(payment.payer.to_bytes())).await?;
    let found = waiting(tx, payment, content).await?;
    let found = found.ok_or_else(Fault::not_found)?;
    let by = row(confirmer.to_bytes());
    if found.declined.is_some() {
        return Err(Fault::General(GeneralError::ChangedMeanwhile));
    }
    let relations = concerned(tx, payment, payee).await?;
    let own = relations.iter().find(|r| r.live && r.trusted == by);
    let relation = own.ok_or_else(Fault::not_found)?.relation;
    // A stopped person confirms nothing for others (`trust.md` §4.1).
    let stopped = stop(tx.optional::<StopRow>((by,)).await?)?;
    if stopped.is_some_and(|s| s.state != TrustStopState::None) {
        return Err(Fault::General(GeneralError::NotAllowed));
    }
    let approval = row(approval.to_bytes());
    match found.confirmed {
        // The repeat of the same confirmation.
        Some((first, _, used)) if first == by && used == approval => return Ok(()),
        Some(_) => return Err(Fault::General(GeneralError::ChangedMeanwhile)),
        None if !found.in_time => return Err(Fault::General(GeneralError::ChangedMeanwhile)),
        None => {}
    }
    if tx.run::<UseApproval>((approval, "payment")).await? != 1 {
        return Err(Fault::General(GeneralError::ApprovalRequired));
    }
    let movement = row(payment.movement.to_bytes());
    let params = (movement, by, relation, approval);
    match tx.run::<ConfirmWait>(params).await? {
        1 => Ok(()),
        _ => Err(Fault::General(GeneralError::ChangedMeanwhile)),
    }
}

impl<P: Ports> TrustModule<P> {
    /// The hash of what the trusted person confirms.
    pub(crate) fn payee_hash(&self, payment: &Payment) -> Vec<u8> {
        self.keys.mac("payee", &[payment.payee.as_bytes()])
    }

    /// The hash of the whole of what is confirmed.
    pub(crate) fn payment_content(&self, payment: &Payment) -> Vec<u8> {
        let mut kinds: Vec<&str> = payment.also.iter().map(|k| k.code()).collect();
        kinds.sort_unstable();
        kinds.dedup();
        let amount = payment.amount.minor_units().to_be_bytes();
        let kinds = kinds.join(",");
        let parts = [
            &amount[..],
            payment.amount.currency().code().as_bytes(),
            payment.payee.as_bytes(),
            kinds.as_bytes(),
        ];
        self.keys.mac("payment", &parts)
    }

    /// Whether this payment waits for a trusted person, is confirmed, held or free. Asked by
    /// `movement` when it prepares and again before it authorises; the first question of a
    /// movement starts the waiting of `trust.trustedAnswerTime`.
    ///
    /// # Errors
    /// `ChangedMeanwhile` for another payer, amount, payee or kind of the same movement, and
    /// without the settings or the database.
    pub async fn trusted_rule(
        &self,
        ctx: &mut Context,
        payment: &Payment,
    ) -> Result<TrustedRule, Refusal<TrustError>> {
        let settings = self.settings().await.ok_or_else(Fault::unanswered)?;
        let waits = (settings.trusted_answer_time, settings.lift_wait);
        let content = self.payment_content(payment);
        let (content, payee) = (&content[..], self.payee_hash(payment));
        let (payee, keys) = (&payee[..], &self.keys);
        self.boundaries.step_boundary(Boundary::new(
            "trust.TrustedRule",
            "trusted_rule 1",
            Moment::BeforeChange,
        ));
        let found = ctx
            .transaction_boxed(Cause::operation(RULE), |tx| {
                Box::pin(async move { rule(tx, payment, (content, payee), waits, keys).await })
            })
            .await?;
        Ok(found)
    }

    /// The confirmation of a payment by a trusted person, who has approved it on the own phone.
    ///
    /// # Errors
    /// `ApprovalRequired` without an approval or for one used before; `NotFound` for the
    /// payer, whoever submits, whoever acts for somebody, and whoever is not or no longer a
    /// trusted person of this payment; `ChangedMeanwhile` for another amount or payee, a
    /// second confirmation and one that comes late; `NotAllowed` for a stopped person.
    pub async fn confirm_payment(
        &self,
        ctx: &mut Context,
        principal: &Principal,
        payment: &Payment,
    ) -> Result<(), Refusal<TrustError>> {
        let (_, confirmer, approved) = confirmed(principal)?;
        if confirmer == payment.payer
            || confirmer == payment.submitted_by
            || principal.acting_for().is_some()
        {
            return Err(Fault::not_found().into());
        }
        let approval = approved.id();
        let content = self.payment_content(payment);
        let (content, payee) = (&content[..], self.payee_hash(payment));
        let payee = &payee[..];
        self.boundaries.step_boundary(Boundary::new(
            "trust.ConfirmPayment",
            "confirm_payment 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation(CONFIRM), |tx| {
            Box::pin(
                async move { confirm(tx, payment, (content, payee), confirmer, approval).await },
            )
        })
        .await?;
        Ok(())
    }
}
