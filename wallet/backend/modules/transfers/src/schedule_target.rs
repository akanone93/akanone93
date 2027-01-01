// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Whom a schedule pays and how: checked when it is approved and again before every run
//! (TRF-040, TRF-043, TRF-046).

use kit_db::Context;
use kit_money::{Currency, Money};

use crate::fault::{Fault, invalid};
use crate::module::TransferModule;
use crate::once::Once;
use crate::ports::{Down, Endpoint, Outside};
use crate::receiver::Details;
use crate::row::Row;
use crate::run::NAME;
use crate::run_ports::{LocalNow, MandateStanding};
use crate::{TransferDayRule, TransferError, TransferNameResult};

/// The endpoint for a stored target: a wallet or a saved account outside.
pub(crate) fn target_end(reference: &str) -> Endpoint {
    let kind = if reference.starts_with("xac_") {
        "bank_account"
    } else {
        "wallet"
    };
    Endpoint {
        kind: kind.to_owned(),
        reference: reference.to_owned(),
    }
}

pub(crate) fn currency_of(row: &Row) -> Result<Currency, Fault> {
    Currency::parse(row.text("currency")?).map_err(|_| Fault::Damaged("currency"))
}

impl<O: Outside> TransferModule<O> {
    /// Whom a schedule pays: a usable own payee, whose name check counts and matches or cannot
    /// be made. A run on a day without banks needs a payee that is reached at once (TRF-043).
    pub(crate) async fn schedule_target(
        &self,
        ctx: &mut Context,
        party: &str,
        once: &Once,
        (payee, rule): (&str, TransferDayRule),
        amount: Money,
    ) -> Result<Endpoint, Fault> {
        let target = self.load(ctx, party, payee).await?;
        let mut to_bank = None;
        let end = match (&target.wallet, &target.details) {
            (Some(wallet), _) if !wallet.may_receive => {
                return Err(TransferError::PayeeNotUsable.into());
            }
            (Some(wallet), _) if wallet.currency != amount.currency() => {
                return Err(invalid("amount"));
            }
            (Some(wallet), _) => target_end(&wallet.wallet_id),
            (None, Details::Account(account)) => {
                let bank = &account.bank_code;
                let (route, _) = self.to_bank(ctx, party, bank, amount, None).await?;
                if rule == TransferDayRule::SameDay && route != "instant_out" {
                    return Err(TransferError::ScheduleInvalid.into());
                }
                to_bank = Some(route);
                let reference = target.payee.external_ref.as_deref();
                target_end(reference.ok_or(Fault::Damaged("payee"))?)
            }
            (None, Details::Person(_)) => return Err(Fault::Damaged("wallet")),
        };
        // Each run looks the account up again, so a register that is silent today delays nothing.
        self.looked_up(&target).await?;
        let check = self.name_check(ctx, party, once, &target, None).await?;
        match check.result {
            TransferNameResult::Match | TransferNameResult::NotPossible => {
                if let Some(route) = to_bank {
                    self.complete(party, (route, amount), &check).await?;
                }
                Ok(end)
            }
            _ => Err(TransferError::NameConfirmationNeeded.into()),
        }
    }

    /// The movement type of this run, or why the schedule must stop before anything is sent
    /// (TRF-043, TRF-046). A part that does not answer is no reason: the run is taken up again.
    pub(crate) async fn may_run(
        &self,
        ctx: &mut Context,
        now: &LocalNow,
        row: &Row,
    ) -> Result<Result<&'static str, &'static str>, Fault> {
        let mandate = row.text("schedule_mandate")?;
        if self.outside.mandate(mandate).await? == MandateStanding::Ended {
            return Ok(Err("mandate_ended"));
        }
        let (party, payee) = (row.text("party")?, row.text("schedule_payee")?);
        let target = match self.load(ctx, party, payee).await {
            Ok(target) => target,
            // Also an account whose bank no network reaches any more.
            Err(Fault::Own(
                TransferError::PayeeNotUsable | TransferError::AccountNumberInvalid,
            )) => {
                return Ok(Err("payee_not_usable"));
            }
            Err(fault) => return Err(fault),
        };
        let amount = Money::new(currency_of(row)?, row.number("schedule_amount")?);
        let (reference, movement_type) = match (&target.wallet, &target.details) {
            (Some(wallet), _) if !wallet.may_receive => return Ok(Err("payee_not_usable")),
            (Some(wallet), _) => (Some(wallet.wallet_id.as_str()), "p2p_transfer"),
            (None, Details::Account(account)) => {
                let bank = &account.bank_code;
                let (route, _) = self.to_bank(ctx, party, bank, amount, None).await?;
                let closed = self.outside.closed_days(&[&now.date]).contains(&now.date);
                if closed && route != "instant_out" && row.text("schedule_rule")? == "same_day" {
                    return Ok(Err("not_instant"));
                }
                (target.payee.external_ref.as_deref(), route)
            }
            (None, Details::Person(_)) => return Err(Fault::Damaged("wallet")),
        };
        if reference != Some(row.text("schedule_target")?) {
            return Ok(Err("payee_changed"));
        }
        let number = row.number("number")?.to_be_bytes();
        let attempt = row.number("attempt")?.to_be_bytes();
        let identity = [row.text("schedule_id")?.as_bytes(), &number, &attempt];
        let once = Once::job(&self.keys, NAME, &identity);
        match self.looked_up(&target).await {
            Ok(true) => {}
            // Nobody is there to be warned, so the run waits for an answer.
            Ok(false) => return Err(Down.into()),
            Err(Fault::Own(TransferError::PayeeNotUsable)) => return Ok(Err("payee_not_usable")),
            Err(fault) => return Err(fault),
        }
        let check = self.name_check(ctx, party, &once, &target, None).await?;
        let same = matches!(
            check.result,
            TransferNameResult::Match | TransferNameResult::NotPossible
        );
        if !same {
            return Ok(Err("name_changed"));
        }
        if target.wallet.is_some() {
            return Ok(Ok(movement_type));
        }
        // The law may ask for more than when the schedule was made (TRF-085).
        match self.complete(party, (movement_type, amount), &check).await {
            Ok(()) => Ok(Ok(movement_type)),
            Err(Fault::Own(TransferError::SenderReceiverDataMissing { .. })) => {
                Ok(Err("data_missing"))
            }
            Err(fault) => Err(fault),
        }
    }
}
