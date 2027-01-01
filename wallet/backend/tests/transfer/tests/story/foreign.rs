// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The bank network, the partner abroad, the settings and the calendar: test parts.

use std::time::Duration;

use kit_contract::Refused;
use kit_money::Currency;
use transfers::{
    AbroadReceiver, Acting, Answered, Bank, BankAccount, Calendar, CancelOutcome, Checked,
    CodeTarget, Corridor, Down, LocalNow, Network, PartyData, RemitReport, Remittances, Rules,
    Settings, TransferFindable, Wish,
};

#[derive(Default)]
pub(crate) struct Foreign(
    /// The local date; empty where no story needs one.
    pub(crate) std::sync::Mutex<String>,
);

impl Network for Foreign {
    async fn reported(&self, _: &BankAccount) -> Answered<transfers::Reported> {
        Ok(transfers::Reported::NoRegister)
    }

    async fn request_return(&self, _: &str, _: &str, _: &str) -> Answered<bool> {
        Err(Down)
    }

    async fn resolve_alias(&self, _: &str) -> Answered<Option<BankAccount>> {
        Ok(None)
    }

    async fn bank(&self, _: &str) -> Answered<Option<Bank>> {
        Ok(None)
    }

    async fn account_fits(&self, _: &BankAccount) -> Answered<bool> {
        Ok(false)
    }

    async fn check_payee(&self, _: &BankAccount, _: Option<&str>) -> Answered<Checked> {
        Ok(Checked::NoAnswer)
    }

    async fn read_code(&self, _: &str) -> Answered<Option<CodeTarget>> {
        Ok(None)
    }
}

impl Remittances for Foreign {
    async fn corridors(&self) -> Answered<Vec<Corridor>> {
        Ok(Vec::new())
    }

    async fn sender_lacks(&self, _: &str, _: &[&str]) -> Answered<Vec<String>> {
        Err(Down)
    }

    async fn keep_receiver(&self, _: &str, _: &AbroadReceiver, _: [u8; 16]) -> Answered<String> {
        Err(Down)
    }

    async fn remittance(&self, _: &str) -> Answered<Option<RemitReport>> {
        Ok(None)
    }

    async fn cancel_remittance(&self, _: &str) -> Answered<CancelOutcome> {
        Err(Down)
    }
}

impl Acting for Foreign {
    async fn may_act(&self, _: &Wish<'_>) -> Answered<Result<(), Refused>> {
        Err(Down)
    }
}

impl Settings for Foreign {
    fn rules(&self) -> Rules {
        Rules {
            check_max_age: Duration::from_mins(10),
            check_timeout: Duration::from_secs(5),
            stop_on_timeout: false,
            lookups_per_hour: 20,
            lookups_per_day: 50,
            ways: kit_contract::Names::NONE,
            findable_default: TransferFindable::Everyone,
            run_minute: 360,
            retry_minutes: [None; 5],
            pause_after: 3,
            preview_count: 3,
            run_lease: Duration::from_mins(1),
            request_lifetime: Duration::from_hours(24),
            requests_per_day: 10,
            requests_per_receiver: 3,
            recall_window: Duration::from_hours(24),
            recall_answer_time: Duration::from_hours(24),
            claim_lifetime: Duration::from_hours(24),
            return_at_original_rate: true,
        }
    }

    fn party_data(&self) -> (Currency, Vec<PartyData>) {
        (Currency::parse("ETB").unwrap(), Vec::new())
    }
}

impl Calendar for Foreign {
    fn local_now(&self) -> LocalNow {
        LocalNow {
            date: self.0.lock().unwrap().clone(),
            minute: 600,
        }
    }

    fn closed_days(&self, _: &[&str]) -> Vec<String> {
        Vec::new()
    }
}
