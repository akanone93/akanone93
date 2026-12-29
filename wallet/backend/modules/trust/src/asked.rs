// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a trusted person sees and may say no to (`TRS-033`, `TRS-034`), and what the choice
//! for first payments means for a payment to a new payee (`TRS-037`).

use core::fmt;

use kit_class::Purpose;
use kit_contract::{PersonalNote, PersonalText, Principal, Refusal};
use kit_db::{At, Cause, Context, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{Instant, MovementId, PartyId};
use kit_money::Money;

use crate::confirm::{Payment, TrustedRule, concerned, waiting};
use crate::fault::Fault;
use crate::module::{TrustModule, row};
use crate::ports::Ports;
use crate::queries::{DeclineWait, Now};
use crate::stop::hold;
use crate::{TrustError, TrustFirstPayment, TrustWarningCode};

/// The name under which the note of a decline is sealed.
pub(crate) fn note_name(movement: MovementId) -> String {
    format!("payment:{movement}")
}

struct Sealing;

impl Purpose for Sealing {
    fn name(&self) -> &'static str {
        "keep_payment_decline"
    }
}

/// Everything that a trusted person is shown of a payment, and nothing else: no balance, no
/// history, no other payment.
#[derive(Clone)]
pub struct TrustedView {
    /// Who pays.
    pub payer_name: PersonalText,
    /// How much.
    pub amount: Money,
    /// To whom.
    pub payee: PersonalText,
    /// The warnings of the payment.
    pub warnings: Vec<TrustWarningCode>,
    /// Until when the answer counts.
    pub until: Instant,
}

impl fmt::Debug for TrustedView {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TrustedView").finish_non_exhaustive()
    }
}

/// When a first payment to a new payee leaves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FirstPaymentRule {
    /// At once.
    AtOnce,
    /// At this time; the review page names it and offers to cancel until then.
    LeavesAt(Instant),
}

/// Stores the decline, once.
async fn decline(
    tx: &mut Tx<'_>,
    payment: &Payment,
    (content, payee): (&[u8], &[u8]),
    by: PartyId,
    note: Option<&[u8]>,
) -> Result<(), Fault> {
    hold(tx, row(payment.payer.to_bytes())).await?;
    let found = waiting(tx, payment, content).await?;
    let found = found.ok_or_else(Fault::not_found)?;
    let relations = concerned(tx, payment, payee).await?;
    let by = row(by.to_bytes());
    if !relations.iter().any(|r| r.live && r.trusted == by) {
        return Err(Fault::not_found());
    }
    if let Some((first, _)) = found.declined {
        return if first == by {
            Ok(())
        } else {
            Err(Fault::General(GeneralError::ChangedMeanwhile))
        };
    }
    let params = (row(payment.movement.to_bytes()), by, note);
    match tx.run::<DeclineWait>(params).await? {
        1 => Ok(()),
        _ => Err(Fault::General(GeneralError::ChangedMeanwhile)),
    }
}

impl<P: Ports> TrustModule<P> {
    /// What the trusted person of a waiting payment is shown.
    ///
    /// # Errors
    /// `NotFound` for everybody who is not a trusted person of exactly this waiting payment.
    pub async fn trusted_view(
        &self,
        ctx: &mut Context,
        principal: &Principal,
        payment: &Payment,
        payer_name: PersonalText,
        warnings: Vec<TrustWarningCode>,
    ) -> Result<TrustedView, Refusal<TrustError>> {
        let asking = principal.party().ok_or_else(Fault::not_found)?;
        match self.trusted_rule(ctx, payment).await? {
            TrustedRule::Waits { trusted, until } if trusted.contains(&asking) => {
                let payee = PersonalText::new(payment.payee.clone());
                Ok(TrustedView {
                    payer_name,
                    amount: payment.amount,
                    payee,
                    warnings,
                    until,
                })
            }
            _ => Err(Fault::not_found().into()),
        }
    }

    /// A trusted person says no, with a note if wanted.
    ///
    /// # Errors
    /// `NotFound` for whoever is no trusted person of this waiting payment;
    /// `ChangedMeanwhile` for a payment that was confirmed, declined by another or has
    /// expired.
    pub async fn decline_payment(
        &self,
        ctx: &mut Context,
        principal: &Principal,
        payment: &Payment,
        note: Option<&PersonalNote>,
    ) -> Result<(), Refusal<TrustError>> {
        let by = principal.party().ok_or_else(Fault::not_found)?;
        if by == payment.payer || by == payment.submitted_by || principal.acting_for().is_some() {
            return Err(Fault::not_found().into());
        }
        let about = note_name(payment.movement);
        let sealed = note
            .map(|n| {
                let text = n.text().reveal_for(&Sealing);
                self.keys.seal(&about, text).ok_or_else(Fault::unanswered)
            })
            .transpose()?;
        let (content, payee) = (self.payment_content(payment), self.payee_hash(payment));
        let (content, payee, sealed) = (&content[..], &payee[..], sealed.as_deref());
        self.boundaries.step_boundary(Boundary::new(
            "trust.DeclinePayment",
            "decline_payment 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("trust.DeclinePayment"), |tx| {
            Box::pin(async move { decline(tx, payment, (content, payee), by, sealed).await })
        })
        .await?;
        Ok(())
    }

    /// What a first payment to a new payee of this payer does: the choice of the person,
    /// made stricter by what the institution sets (`TRS-030`, `TRS-036`, `TRS-037`).
    ///
    /// # Errors
    /// `NewPayeesOff` where new payees are refused, and without the choice, the floor or the
    /// database: what is not known is not at once.
    pub async fn first_payment_rule(
        &self,
        ctx: &mut Context,
        payer: PartyId,
    ) -> Result<FirstPaymentRule, Refusal<TrustError>> {
        let chosen = self.chosen_now(ctx, payer).await?;
        if chosen.now.first == TrustFirstPayment::Off {
            return Err(TrustError::NewPayeesOff.into());
        }
        let floor = self.ask(self.ports.first_payment_floor(payer)).await;
        let floor = floor.ok_or_else(Fault::unanswered)?.as_secs();
        let own = u64::try_from(chosen.now.wait).map_err(|_| Fault::Damaged("wait"))?;
        let own = match chosen.now.first {
            TrustFirstPayment::Wait => own,
            _ => 0,
        };
        let wait = own.max(floor);
        if wait == 0 {
            return Ok(FirstPaymentRule::AtOnce);
        }
        let now = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let now = rx.optional::<Now>(()).await;
                    now.map_err(Fault::from)
                })
            })
            .await?;
        let At(now) = now.ok_or(Fault::Damaged("now"))?.0;
        let millis = i64::try_from(wait.saturating_mul(1000)).ok();
        let at = millis.and_then(|m| now.unix_millis().checked_add(m));
        let at = at.and_then(|m| Instant::from_unix_millis(m).ok());
        Ok(FirstPaymentRule::LeavesAt(
            at.ok_or(Fault::Damaged("wait"))?,
        ))
    }
}
