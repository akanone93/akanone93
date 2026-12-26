// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What stands for a part that does not reach this program yet: it answers that nothing is
//! known, never that all is well.

use kit_contract::{Confirmation, Refused};
use kit_db::{DbError, Tx, Work};
use kit_errors::GeneralError;
use kit_ids::MandateId;
use ledger::LedgerEvent;
use movement::{Ends, EndsPage, MandateGuard, NoAnswer, PinCheck, SealedPin};

/// No sealed PIN is accepted.
pub struct NoPin;

impl PinCheck for NoPin {
    fn check<'a>(&'a self, _: SealedPin<'a>) -> Work<'a, (), Refused> {
        Box::pin(async { Err(GeneralError::FeatureDisabled.into()) })
    }
}

/// No mandate is entered or ended.
pub struct NoGuard;

impl MandateGuard for NoGuard {
    fn register<'a>(&'a self, _: MandateId, _: &'a Confirmation) -> Work<'a, (), Refused> {
        Box::pin(async { Err(GeneralError::FeatureDisabled.into()) })
    }

    fn end(&self, _: MandateId) -> Work<'_, (), Refused> {
        Box::pin(async { Err(GeneralError::FeatureDisabled.into()) })
    }
}

/// Nobody can say what has ended: movements wait.
pub struct NoEnds;

impl Ends for NoEnds {
    fn since<'a>(&'a self, _: Option<&'a str>) -> Work<'a, EndsPage, NoAnswer> {
        Box::pin(async { Err(NoAnswer) })
    }
}

/// The events of ledger and wallets, which no publisher takes yet.
pub struct Silent;

impl ledger::Outbox for Silent {
    fn write<'t>(&'t self, _: &'t mut Tx<'_>, _: LedgerEvent) -> Work<'t, (), DbError> {
        Box::pin(async { Ok(()) })
    }
}

impl wallets::Outbox for Silent {
    fn write<'t>(
        &'t self,
        _: &'t mut Tx<'_>,
        _: String,
        _: wallets::WalletEvent,
    ) -> Work<'t, (), DbError> {
        Box::pin(async { Ok(()) })
    }
}

impl wallets::Stops for Silent {
    fn holds<'t>(
        &'t self,
        _: &'t mut kit_db::Tx<'_>,
        _: &'t wallets::About,
    ) -> kit_db::Work<'t, Option<bool>, kit_db::DbError> {
        Box::pin(async { Ok(None) })
    }
}
