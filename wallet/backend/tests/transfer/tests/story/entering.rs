// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The world of `payment` has no guard of mandates, so none ever becomes active. Here one
//! enters every mandate, in place of `wallet/guard`, which is not wired. Everything else that
//! the world asks of its `Silent` is answered as there.

use kit_contract::{Confirmation, Refused};
use kit_db::{DbError, Tx, Work};
use kit_ids::{MandateId, PartyId};
use kit_money::Money;
use ledger::LedgerEvent;
use movement::{MandateGuard, Screened, Screening};

use crate::of_payment::Silent as There;

/// The `Silent` of the world, except that a mandate is entered and ended.
pub(crate) struct Silent;

impl MandateGuard for Silent {
    fn register<'a>(&'a self, _: MandateId, _: &'a Confirmation) -> Work<'a, (), Refused> {
        Box::pin(async { Ok(()) })
    }

    fn end(&self, _: MandateId) -> Work<'_, (), Refused> {
        Box::pin(async { Ok(()) })
    }
}

impl ledger::Outbox for Silent {
    fn write<'t>(&'t self, tx: &'t mut Tx<'_>, event: LedgerEvent) -> Work<'t, (), DbError> {
        ledger::Outbox::write(&There, tx, event)
    }
}

impl parties::Outbox for Silent {
    fn write<'t>(
        &'t self,
        tx: &'t mut Tx<'_>,
        subject: String,
        event: parties::PartyEvent,
    ) -> Work<'t, (), DbError> {
        parties::Outbox::write(&There, tx, subject, event)
    }
}

impl wallets::Outbox for Silent {
    fn write<'t>(
        &'t self,
        tx: &'t mut Tx<'_>,
        subject: String,
        event: wallets::WalletEvent,
    ) -> Work<'t, (), DbError> {
        wallets::Outbox::write(&There, tx, subject, event)
    }
}

impl wallets::Stops for Silent {
    fn holds<'t>(
        &'t self,
        tx: &'t mut Tx<'_>,
        about: &'t wallets::About,
    ) -> Work<'t, Option<bool>, DbError> {
        There.holds(tx, about)
    }
}

impl Screening for Silent {
    fn screen<'t>(
        &'t self,
        tx: &'t mut Tx<'_>,
        from: PartyId,
        to: PartyId,
        amount: Money,
    ) -> Work<'t, Screened, DbError> {
        There.screen(tx, from, to, amount)
    }

    fn risk_hint<'t>(
        &'t self,
        tx: &'t mut Tx<'_>,
        from: PartyId,
        to: PartyId,
    ) -> Work<'t, Option<String>, DbError> {
        There.risk_hint(tx, from, to)
    }
}
