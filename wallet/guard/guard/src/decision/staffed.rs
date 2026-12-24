// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Steps 4 and 5 for the classes `rule` and `staff`: money that goes to a registered account
//! without a confirmation of a customer for each payment.

use proofs::{MovementType, Refusal, StaffKind, Word as _};

use super::Use;
use super::classes::Bench;
use super::facts::Registered;
use super::order::Order;
use crate::canonical::Sheet;
use crate::policy::PolicyContent;
use crate::refusal::GuardError::{self, ContentDiffers, EvidenceInvalid};
use crate::request::{Evidence, Item, StaffSignature};
use crate::staff::When;

/// What staff sign for a type of movement, who may prepare it and who may approve it. A type
/// without a line cannot be ordered by staff.
const fn work(act: MovementType) -> Option<(StaffKind, &'static str, &'static str)> {
    use MovementType as M;
    match act {
        M::SettlementPayout | M::NetworkSettlement | M::NetworkCost | M::IncomeWithdrawal => {
            Some((
                StaffKind::Batch,
                "wallet.settlement.prepare",
                "wallet.settlement.approve",
            ))
        }
        M::LoanDisbursement => Some((
            StaffKind::Batch,
            "wallet.lending.decide",
            "wallet.lending.decide",
        )),
        M::Adjustment | M::LoanWriteoff => Some((
            StaffKind::Adjustment,
            "wallet.ops.adjust.prepare",
            "wallet.ops.adjust.approve",
        )),
        M::Reversal => Some((
            StaffKind::Reversal,
            "wallet.movement.reverse",
            "wallet.movement.reverse",
        )),
        _ => None,
    }
}

/// The complete content of one payment that staff sign, whose hash stands in `digest`. It names
/// the destination by its hash, because the safety console holds no account number.
pub(crate) fn complete(order: &Order) -> Result<String, Refusal> {
    Sheet::default()
        .text("movement", &order.movement)
        .text("type", order.act.write())
        .text("exit", order.exit.write())
        .text("amount", order.amount.minor_units().to_string())
        .text("currency", order.amount.currency().write())
        .text("to", order.to_hash.write())
        .text("from", order.from.write())
        .text("payer", order.payer.write())
        .write()
}

impl Bench<'_, '_> {
    /// The registered account of this instruction, if it may be used already.
    pub(super) fn registered(&mut self) -> Result<Registered, GuardError> {
        let registered = self.registers.destination.clone();
        let registered = registered
            .filter(|one| one.to_hash == self.order.to_hash)
            .ok_or(EvidenceInvalid)?;
        if self.desk.now < registered.usable_from {
            return Err(GuardError::DestinationWaiting {
                again: Some(registered.usable_from),
            });
        }
        self.backed.registered = Some(registered.clone());
        Ok(registered)
    }

    /// As [`Bench::registered`], if the account belongs to the institution.
    pub(super) fn registered_of_institution(&mut self) -> Result<(), GuardError> {
        if self.registered()?.owner == self.desk.home.institution {
            Ok(())
        } else {
            Err(EvidenceInvalid)
        }
    }

    /// Whether the amount is above the guard's own step. Without a step in this currency every
    /// amount is.
    fn is_above_step(&self) -> bool {
        let steps = &self.registers.policy.content.staff_step;
        let step = PolicyContent::amount_of(steps, self.order.amount.currency());
        step.is_none_or(|step| self.order.amount.minor_units() > step)
    }

    /// A signed rule pays only to the registered account of the one whose money it is. Above the
    /// step two of the staff must have signed as well.
    pub(super) fn rule(&mut self) -> Result<(), GuardError> {
        let registered = self.registered()?;
        let own = match self.order.act {
            // The borrower has confirmed the contract, and the account was compared there.
            MovementType::LoanDisbursement => true,
            _ => registered.owner == self.order.payer,
        };
        let staff = |one: &Evidence| matches!(one, Evidence::Staff { .. });
        if !own || (self.is_above_step() && !self.request.evidence.iter().any(staff)) {
            return Err(EvidenceInvalid);
        }
        Ok(())
    }

    /// Two of the staff have signed this payment, or a list that contains it.
    pub(super) fn staff(
        &mut self,
        signatures: &[StaffSignature],
        item: Option<&Item>,
    ) -> Result<(), GuardError> {
        self.registered()?;
        let (kind, prepares, approves) = work(self.order.act).ok_or(EvidenceInvalid)?;
        let when = When {
            now: self.desk.now,
            day_begins: self.desk.home.day_begins(),
            origins: &self.desk.home.origins,
        };
        let two = self
            .registers
            .staff
            .check_two(signatures, (&[prepares], approves), when)
            .ok_or(EvidenceInvalid)?;
        if two.content.kind != kind || (self.is_above_step() && !two.in_console) {
            return Err(EvidenceInvalid);
        }
        let signed = &two.content;
        let (Some(amount), Some(currency)) = (signed.amount, &signed.currency) else {
            return Err(EvidenceInvalid);
        };
        if *currency != *self.order.amount.currency() {
            return Err(ContentDiffers);
        }
        let (items, most_amount) = if let Some(item) = item {
            // A list names no type: only an operation that stands for exactly one pays by list.
            if self.order.act != MovementType::SettlementPayout
                || signed.op.as_str() != "settlement.ApproveBatch"
            {
                return Err(EvidenceInvalid);
            }
            self.leads_to(item, signed.digest)?;
            self.backed.item = Some(item.n);
            (vec![format!("item {}", item.n)], Some(amount.minor_units()))
        } else {
            let complete = complete(self.order).map_err(|_| EvidenceInvalid)?;
            let same = signed.reference.as_str() == self.order.movement
                && amount.minor_units() == self.order.amount.minor_units()
                && signed.to.as_ref().map(|to| to.as_str().to_owned())
                    == Some(self.order.to_hash.write())
                && signed.compare(complete.as_bytes()).is_ok();
            if !same {
                return Err(ContentDiffers);
            }
            (vec!["-".into()], None)
        };
        self.backed.evidence.get_or_insert(signed.digest);
        self.backed.uses.push(Use {
            reference: format!("staff {}", signed.reference.as_str()),
            kind: "staff",
            hash: signed.digest,
            party: self.order.payer.write(),
            items,
            most_amount,
            most_count: None,
        });
        Ok(())
    }
}
