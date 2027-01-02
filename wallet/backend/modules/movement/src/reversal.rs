// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Reversals by the institution: the whole mirror of a completed movement, by two staff
//! (movement.md `MOV-042`, `MOV-044`). A part, a block and a claim are refused: the ledger
//! reverses a journal only whole (`LED-022`).

use crate::booking::{Act, POST, Stopped};
use crate::engine::{Engine, Fault, row};
use crate::journal::{definition_of, lines};
use crate::process::step;
use crate::queries::{HashOf, PutReversal, PutReversalClaim, ReasonOf, ReversalState, Reversible};
use crate::stored::load;
use crate::taxes::cut;
use crate::{
    MovementError, MovementReversalRest, MovementState, ReverseRequest, ReverseResponse, op,
};
use kit_contract::{Admitted, Approval, Call, Module, Principal};
use kit_db::{Cause, Context, Digest, ProofClass, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{Instant, JournalId, MovementId, MovementReference};
use kit_money::Money;
use ledger::LedgerSide;
use pricing_limits::{GiveBack, LineKind, Payer, Price, PriceLine, Refund};
use std::sync::PoisonError;
use wallets::provider::{FirstThenBook as _, ReverseRequest as Mirror};
use wallets::provider::{PostRequest, ProviderLine};

/// What the first part of the booking stores.
#[derive(Clone)]
pub(crate) struct Reversal {
    original: MovementId,
    principal: String,
    key: RowId,
    staff: [String; 2],
    reason: String,
    reference: String,
    /// What goes back of what the receiver got, and of fee and tax.
    amount: i64,
    back: i64,
    /// Whether the rest that the receiver no longer has is claimed, and how much it is.
    claims: bool,
    claim: i64,
}

impl Engine {
    /// Undoes a completed movement as a new movement of the type `reversal`. The same key of the
    /// same person answers the movement that it made.
    ///
    /// # Errors
    /// `NotReversible` for a movement that is not completed or of another type, and with the
    /// possible part where the receiver no longer has the money; `RefundExceedsPayment` above
    /// what is left to give back; the refusals of the wallet and the ledger.
    pub async fn reverse(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Reverse>,
        request: ReverseRequest,
    ) -> Result<ReverseResponse, Fault> {
        admitted
            .demand(&[Approval::FourEyes, Approval::Reason])
            .map_err(Fault::General)?;
        let signed = admitted.evidence().signed();
        let signed = signed.ok_or(Fault::General(GeneralError::NotAuthenticated))?;
        let second = signed
            .second()
            .ok_or(Fault::General(GeneralError::ApprovalRequired))?;
        let id = MovementId::new(&*self.parts.clock, &*self.parts.random);
        let one = Reversal {
            original: request.movement_id,
            principal: format!("staff:{}", signed.staff()),
            key: crate::submit::key_of(admitted.key())?,
            staff: [signed.staff().to_string(), second.to_string()],
            reason: request.reason_code.as_str().to_owned(),
            reference: MovementReference::new(&*self.parts.random).to_string(),
            amount: 0,
            back: 0,
            claims: request.rest == Some(MovementReversalRest::Claim),
            claim: 0,
        };
        // No port blocks money that is still to come.
        if request.rest == Some(MovementReversalRest::Block) {
            return Err(MovementError::NotReversible { possible: None }.into());
        }
        let amount = request.amount;
        let cause = Cause::operation("movement.Reverse");
        self.boundaries.step_boundary(Boundary::new(
            "movement.Reverse",
            "reverse",
            Moment::BeforeChange,
        ));
        let found = ctx.transaction_boxed(cause, |tx| {
            Box::pin(self.reversible(tx, one.clone(), amount))
        });
        match found.await? {
            Found::Made(made) => return self.reversal(ctx, made).await,
            Found::Plan(plan) => {
                self.book_reversal(ctx, id, *plan, request.reason_code)
                    .await?;
            }
        }
        self.reversal(ctx, id).await
    }

    /// Books the whole mirror, or a new journal of what goes back.
    async fn book_reversal(
        &self,
        ctx: &mut Context,
        id: MovementId,
        plan: Plan,
        reason_code: kit_contract::Code,
    ) -> Result<(), Fault> {
        let principal = Principal::module(self.parts.cell, Module::Movement, "movement.Submit")
            .ok_or(Fault::Damaged("purpose"))?;
        let deadline = Instant::from_unix_millis(self.now().saturating_add(30_000))
            .map_err(|_| Fault::Damaged("instant"))?;
        let call = Call::new(principal, deadline).with_key(crate::booking::key_of_step(id, POST)?);
        let proof = (ProofClass::Staff, plan.hash);
        let booking = self.booking(id, Act::Reversed(Box::new(plan.one)), proof);
        let provider = &self.parts.provider;
        let posted = match plan.journal {
            Booked::Mirror(posting_id) => {
                let admitted = Admitted::check(&call).map_err(Fault::General)?;
                let request = Mirror {
                    posting_id,
                    lines: Vec::new(),
                    reason_code,
                };
                let posted = provider.reverse_after(ctx, &admitted, request, &booking, &booking);
                posted.await.map(drop)
            }
            Booked::Part(lines) => {
                let admitted = Admitted::check(&call).map_err(Fault::General)?;
                let request = self.part_request(id, lines)?;
                let posted = provider.post_after(ctx, &admitted, request, &booking, &booking);
                posted.await.map(drop)
            }
        };
        if let Err(halt) = posted {
            let stopped = booking.stopped.into_inner();
            return Err(match stopped.unwrap_or_else(PoisonError::into_inner) {
                Some(Stopped::Failed(fault)) => *fault,
                _ => match halt.pass() {
                    kit_contract::Halted::Refused(refused) => Fault::Booking(Box::new(refused)),
                    kit_contract::Halted::Unknown(_) => Fault::Unresolved,
                },
            });
        }
        Ok(())
    }

    /// The journal of a part: a new one, without the ledger's `reverses`.
    fn part_request(&self, id: MovementId, lines: Vec<ProviderLine>) -> Result<PostRequest, Fault> {
        let damaged = || Fault::Damaged("instant");
        let now = Instant::from_unix_millis(self.now()).map_err(|_| damaged())?;
        let zone = &self.parts.zone;
        Ok(PostRequest {
            movement_id: id,
            // The ledger keeps the kind `reversal` for its own mirrors.
            r#type: kit_contract::Code::parse("partial_reversal")
                .map_err(|_| Fault::Damaged("type"))?,
            lines,
            value_date: zone
                .business_date(now, self.parts.closing)
                .map_err(|_| damaged())?,
            approved_by: Vec::new(),
        })
    }

    /// What goes back and how it is booked (`MOV-043`, `MOV-044`, `PRL-006`).
    async fn reversible(
        &self,
        tx: &mut Tx<'_>,
        mut one: Reversal,
        amount: Option<Money>,
    ) -> Result<Found, Fault> {
        if let Some(made) = Self::made(tx, &one, amount).await? {
            return Ok(Found::Made(made));
        }
        let refused = || MovementError::NotReversible { possible: None };
        let mut original = load(tx, one.original).await?.ok_or_else(refused)?;
        let id = row(one.original.to_bytes());
        let journal = tx.optional::<Reversible>((id,)).await?;
        let journal = journal.and_then(|(found,)| found).ok_or_else(refused)?;
        let state = tx.optional::<ReversalState>((id,)).await?;
        let (given, funds, rule) = state.ok_or(Fault::Damaged("movement"))?;
        let got = original.movement.received;
        let (now, claim) = if one.claims {
            part_and_claim(got, (given, funds), amount)?
        } else {
            (part_of(got, (given, funds), amount)?, 0)
        };
        let (fee, tax) = charges_back(&rule, (original.fee, original.tax), got, (given, now))?;
        let back = fee.checked_add(tax)?;
        (one.amount, one.back, one.claim) = (now.minor_units(), back.minor_units(), claim);
        let text = format!("{} {}", one.original, one.reason);
        let hash = tx.optional::<HashOf>((text.as_str(),)).await?;
        let (hash,) = hash.ok_or(Fault::Damaged("hash"))?;
        let whole = given == 0 && now == got && back == original.fee.checked_add(original.tax)?;
        let journal = if whole {
            let journal = JournalId::from_bytes(*journal.as_bytes());
            Booked::Mirror(journal.map_err(|_| Fault::Damaged("journal"))?)
        } else {
            let definition = definition_of(&original)?;
            original.movement.amount = now;
            original.movement.received = now;
            original.movement.total = Some(now.checked_add(back)?);
            let first = match Money::new(got.currency(), given) {
                none if given == 0 => none.minor_units(),
                before => charges_back(&rule, (original.fee, original.tax), got, (0, before))?
                    .1
                    .minor_units(),
            };
            let last = first.checked_add(tax.minor_units());
            original.taxes = cut(&original.taxes, first, last.ok_or(Fault::Damaged("tax"))?)?;
            (original.fee, original.tax) = (fee, tax);
            let mut lines = lines(definition, &original, None)?;
            for line in &mut lines {
                line.side = match line.side {
                    LedgerSide::Debit => LedgerSide::Credit,
                    LedgerSide::Credit => LedgerSide::Debit,
                };
            }
            Booked::Part(lines)
        };
        Ok(Found::Plan(Box::new(Plan { one, hash, journal })))
    }

    /// The movement that this key has made before, for the same original, reason and amount.
    async fn made(
        tx: &mut Tx<'_>,
        one: &Reversal,
        amount: Option<kit_money::Money>,
    ) -> Result<Option<MovementId>, Fault> {
        let found = tx
            .optional::<crate::queries::FindKey>((one.principal.as_str(), one.key))
            .await?;
        let Some((id,)) = found else {
            return Ok(None);
        };
        let id = MovementId::from_bytes(*id.as_bytes()).map_err(|_| Fault::Damaged("movement"))?;
        let kept = load(tx, id).await?.ok_or(Fault::Damaged("movement"))?;
        let reason = tx.optional::<ReasonOf>((row(id.to_bytes()),)).await?;
        if kept.movement.parent_id != Some(one.original)
            || reason.is_none_or(|(reason, claim)| {
                let whole = kept.movement.amount.minor_units().checked_add(claim);
                let same = |asked: Money| {
                    asked.currency() == kept.movement.amount.currency()
                        && Some(asked.minor_units()) == whole
                };
                reason != one.reason || (claim > 0 && !one.claims) || !amount.is_none_or(same)
            })
        {
            return Err(Fault::General(GeneralError::KeyReused));
        }
        Ok(Some(id))
    }

    async fn reversal(&self, ctx: &mut Context, id: MovementId) -> Result<ReverseResponse, Fault> {
        let cause = Cause::operation("movement.Reverse");
        self.boundaries.step_boundary(Boundary::new(
            "movement.Reverse",
            "reversal",
            Moment::BeforeChange,
        ));
        let found = ctx.transaction_boxed(cause, |tx| {
            Box::pin(async move {
                let movement = load(tx, id).await?.ok_or(Fault::Damaged("movement"))?;
                let movement = movement.movement;
                let parent = movement.parent_id.ok_or(Fault::Damaged("movement"))?;
                let original = load(tx, parent).await?.ok_or(Fault::Damaged("movement"))?;
                let state = tx
                    .optional::<ReversalState>((row(parent.to_bytes()),))
                    .await?;
                let (given, ..) = state.ok_or(Fault::Damaged("movement"))?;
                let got = original.movement.received;
                let left = got.checked_sub(Money::new(got.currency(), given))?;
                let rest = (left.minor_units() > 0).then_some(left);
                Ok::<_, Fault>(ReverseResponse { movement, rest })
            })
        });
        found.await
    }

    /// The first part of the booking: the movement and its end, with the mirror.
    pub(crate) async fn reversed(
        &self,
        tx: &mut Tx<'_>,
        id: MovementId,
        one: &Reversal,
    ) -> Result<bool, Fault> {
        use MovementState::{Authorised, Checking, Completed, Received};
        let stored = tx
            .optional::<PutReversal>((
                row(id.to_bytes()),
                one.reference.as_str(),
                row(one.original.to_bytes()),
                one.principal.as_str(),
                one.key,
                one.staff[0].as_str(),
                one.staff[1].as_str(),
                one.reason.as_str(),
                self.now(),
                one.amount,
                one.back,
            ))
            .await?;
        if stored != Some((true,)) {
            return Err(MovementError::NotReversible { possible: None }.into());
        }
        if one.claim > 0 {
            let claim = (row(id.to_bytes()), row(one.original.to_bytes()), one.claim);
            // What is claimed once is not claimed again.
            if tx.run::<PutReversalClaim>(claim).await? == 0 {
                return Err(MovementError::NotReversible { possible: None }.into());
            }
        }
        for change in [
            (Received, Checking),
            (Checking, Authorised),
            (Authorised, Completed),
        ] {
            step(tx, id, change, None, self.now()).await?;
        }
        Ok(true)
    }
}

enum Found {
    Made(MovementId),
    Plan(Box<Plan>),
}

struct Plan {
    one: Reversal,
    hash: Digest,
    journal: Booked,
}

enum Booked {
    Mirror(JournalId),
    Part(Vec<ProviderLine>),
}

/// The part of `got` that goes back now: what is asked, or all that is left, if the receiver
/// still has it.
fn part_of(got: Money, (given, funds): (i64, i64), asked: Option<Money>) -> Result<Money, Fault> {
    let refused = || MovementError::NotReversible { possible: None };
    let currency = got.currency();
    let left = got.checked_sub(Money::new(currency, given))?;
    let now = asked.unwrap_or(left);
    if now.currency() != currency || now.minor_units() < 0 {
        return Err(refused().into());
    }
    if left.minor_units() <= 0 || now.checked_cmp(left)?.is_gt() {
        return Err(MovementError::RefundExceedsPayment { largest: left }.into());
    }
    if now.minor_units() == 0 {
        return Err(refused().into());
    }
    if now.minor_units() > funds {
        let possible = Some(Money::new(currency, funds.min(left.minor_units())));
        return Err(MovementError::NotReversible { possible }.into());
    }
    Ok(now)
}

/// As [`part_of`], where the receiver has less: what is there goes back, and the rest is the
/// claim. Without anything to take back there is no reversal, and so no claim.
fn part_and_claim(
    got: Money,
    state: (i64, i64),
    asked: Option<Money>,
) -> Result<(Money, i64), Fault> {
    let currency = got.currency();
    let wanted = part_of(got, (state.0, i64::MAX), asked)?;
    let there = Money::new(currency, state.1.min(wanted.minor_units()));
    if there.minor_units() <= 0 {
        // No movement over nothing, and so no claim: the answer says that nothing is left.
        let possible = Some(Money::new(currency, 0));
        return Err(MovementError::NotReversible { possible }.into());
    }
    let now = part_of(got, state, Some(there))?;
    Ok((now, wanted.checked_sub(now)?.minor_units()))
}

/// The fee and the tax that go back with `now` of the `got`, after `given` has gone back, as
/// the fee rule says. The tax follows the fee.
pub(crate) fn charges_back(
    rule: &str,
    (fee, tax): (Money, Money),
    got: Money,
    (given, now): (i64, Money),
) -> Result<(Money, Money), Fault> {
    let damaged = |_| Fault::Damaged("price");
    let give_back = match rule {
        "full" => GiveBack::Full,
        "proportion" => GiveBack::Proportion,
        "none" => GiveBack::None,
        _ => return Err(Fault::Damaged("fee rule")),
    };
    let code = |text| crate::price::pricing_code(text);
    let line = |name, kind, amount| -> Result<PriceLine, Fault> {
        Ok(PriceLine {
            code: code(name)?,
            kind,
            payer: Payer::Source,
            amount,
        })
    };
    let on_fee = LineKind::TaxOnFee {
        charge: code("fee")?,
        account: code("tax")?,
    };
    let price = Price {
        amount: got.require_positive().map_err(damaged)?,
        schedule: (code("kept")?, 1),
        rule: code("kept")?,
        lines: vec![line("fee", LineKind::Fee, fee)?, line("tax", on_fee, tax)?],
        waived: Vec::new(),
        free: None,
        give_back,
        source_pays: got,
        receiver_gets: got,
    };
    let refund = Refund {
        before: Money::new(got.currency(), given),
        now: now.require_positive().map_err(damaged)?,
    };
    let zero = Money::new(got.currency(), 0);
    let (mut fee, mut tax) = (zero, zero);
    for part in pricing_limits::give_back(&price, &refund)? {
        match part.kind {
            LineKind::Fee => fee = part.amount,
            LineKind::TaxOnFee { .. } | LineKind::TaxOnAmount { .. } => tax = part.amount,
        }
    }
    Ok((fee, tax))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::charges_back;
    use kit_money::{Currency, Money};

    // Verifies: PRL-006, MOV-044.
    #[test]
    fn charges_go_back_as_the_fee_rule_says() {
        let money = |units| Money::new(Currency::parse("ETB").unwrap(), units);
        let back = |rule, given, now| {
            let charges = (money(100), money(15));
            let (fee, tax) =
                charges_back(rule, charges, money(1_000), (given, money(now))).unwrap();
            (fee.minor_units(), tax.minor_units())
        };
        for (rule, first, second) in [
            ("full", (100, 15), (0, 0)),
            ("proportion", (40, 6), (60, 9)),
            ("none", (0, 0), (0, 0)),
        ] {
            assert_eq!(back(rule, 0, 400), first, "{rule}");
            assert_eq!(back(rule, 400, 600), second, "{rule}");
        }
    }
}
