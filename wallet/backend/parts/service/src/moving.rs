// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module `migration` in this program, and what it knows of the rest of the cell. Files are
//! taken and checked here. What needs a system outside, the old one or a copy of this one, has no
//! other side yet: it is not known, so that no run starts and no customer is switched.

use std::sync::Arc;
use std::time::Duration;

use kit_contract::shared::queue::QueueItem;
use kit_contract::{Code, Module};
use kit_db::Database;
use kit_ids::{CellId, PartyId, Random, SystemClock};
use kit_jobs::Step;
use kit_money::{Instant, Money};
use kit_program::alerts::Alerts;
use kit_program::config::ConfigFault;
use kit_program::jobs::done;

use kit_program::part::{Common, ModuleKeys, Offer};
use kit_program::run::StartFault;
use migration::{
    Environments, ExportControl, ExportFile, Figures, Keys, Member, MigrationModule, Movement,
    Notice, PortError, Ports, Report, Side, Standing, WalletBalance, Work,
};
use standing::{Chosen, Live};

use crate::around::Around;
use crate::net::Net;

const REGISTER: &str = include_str!("../../../../registers/settings/migration.json");

/// What the institution has chosen.
#[derive(Debug, PartialEq, Eq)]
struct Values {
    history_months: u32,
    old_code_days: u32,
    file_days: u32,
    batch: u32,
    attempts: u32,
    way_back_days: u32,
    end_notice_days: u32,
    hypercare_days: u32,
    export_days: u32,
}

impl Values {
    fn read(chosen: &Chosen) -> Result<Self, ConfigFault> {
        let days = |key, time: Duration| {
            let days = u32::try_from(time.as_secs().div_euclid(86_400));
            days.map_err(|_| ConfigFault::Invalid(key, "a span"))
        };
        let span = |key| days(key, chosen.span(key)?);
        let old_code = "migration.oldCodeLifetime";
        Ok(Self {
            history_months: chosen.count("migration.historyMonths")?,
            old_code_days: days(old_code, chosen.months(old_code)?)?,
            file_days: span("migration.fileRetention")?,
            batch: chosen.count("migration.batchSize")?,
            attempts: chosen.count("migration.batchAttempts")?,
            way_back_days: span("migration.wayBackPeriod")?,
            end_notice_days: span("migration.endNotice")?,
            hypercare_days: span("migration.hypercarePeriod")?,
            export_days: span("migration.exportDeadline")?,
        })
    }
}

struct Told {
    values: Arc<Live<Values>>,
    cell: CellId,
}

impl migration::Settings for Told {
    fn old_code_lifetime_days(&self) -> u32 {
        self.values.now().old_code_days
    }
    fn file_retention_days(&self) -> u32 {
        self.values.now().file_days
    }
    fn max_file_bytes(&self) -> u64 {
        // A file comes in one request, and no larger one reaches a program.
        u64::try_from(kit_program::server::MOST_REQUEST).unwrap_or(0)
    }
    fn batch(&self) -> u32 {
        self.values.now().batch
    }
    fn batch_attempts(&self) -> u32 {
        self.values.now().attempts
    }
    fn batches_per_pass(&self) -> u32 {
        1
    }
    fn room(&self) -> bool {
        // Nobody says how busy the cell is, and payments go first (`MIG-052`).
        false
    }
    fn way_back_days(&self) -> u32 {
        self.values.now().way_back_days
    }
    fn end_notice_days(&self) -> u32 {
        self.values.now().end_notice_days
    }
    fn old_app_end(&self) -> Option<Instant> {
        None
    }
    fn export_deadline_days(&self) -> u32 {
        self.values.now().export_days
    }
    fn history_months(&self) -> u32 {
        self.values.now().history_months
    }
    fn institution(&self) -> Option<CellId> {
        Some(self.cell)
    }
    fn hypercare_days(&self) -> u32 {
        self.values.now().hypercare_days
    }
}

/// The other side that does not exist yet. Only an alarm gets through.
struct Absent(Alerts);

fn unknown<'a, T: Send + 'a>() -> Work<'a, T> {
    Box::pin(std::future::ready(Err(PortError::Unknown)))
}

/// The queue of staff, which another program keeps.
struct Desk(Arc<Net>);

impl migration::Desk for Desk {
    fn put<'a>(&'a self, item: &'a QueueItem) -> Work<'a, ()> {
        Box::pin(async move {
            let put = self.0.asking().queue_put(item.clone());
            put.await.map_err(|_| PortError::Unknown)
        })
    }
    fn withdraw<'a>(&'a self, id: &'a str) -> Work<'a, ()> {
        Box::pin(async move {
            let id = Code::parse(id).map_err(|_| PortError::Unknown)?;
            let gone = self.0.asking().queue_withdraw(id);
            gone.await.map_err(|_| PortError::Unknown)
        })
    }
}

impl migration::OldSystem for Absent {
    fn stop(&self, _: PartyId) -> Work<'_, Standing> {
        unknown()
    }
    fn release(&self, _: PartyId) -> Work<'_, ()> {
        unknown()
    }
    fn moved(&self, _: PartyId) -> Work<'_, ()> {
        unknown()
    }
    fn deliver<'a>(&'a self, _: PartyId, _: &'a [Movement]) -> Work<'a, ()> {
        unknown()
    }
}

impl migration::NewSystem for Absent {
    fn first_sign_in(&self, _: PartyId) -> Work<'_, bool> {
        unknown()
    }
    fn balances(&self, _: PartyId) -> Work<'_, Vec<Money>> {
        unknown()
    }
    fn hold_pending<'a>(&'a self, _: PartyId, _: &'a [Money]) -> Work<'a, ()> {
        unknown()
    }
    fn release_pending(&self, _: PartyId) -> Work<'_, ()> {
        unknown()
    }
    fn accept_payments(&self, _: PartyId, _: bool) -> Work<'_, ()> {
        unknown()
    }
    fn movements_since(&self, _: PartyId, _: Instant) -> Work<'_, Vec<Movement>> {
        unknown()
    }
    fn announce_end(&self, _: Instant) -> Work<'_, ()> {
        unknown()
    }
}

impl migration::Launch for Absent {
    fn figures(&self) -> Work<'_, Figures> {
        unknown()
    }
    fn members<'a>(&'a self, _: &'a [PartyId]) -> Work<'a, Vec<Member>> {
        unknown()
    }
    fn invite<'a>(&'a self, _: &'a [Notice]) -> Work<'a, ()> {
        unknown()
    }
    fn alert<'a>(&'a self, _: u8, _: &'a str) -> Work<'a, ()> {
        self.0.raise("migration.stopLimit");
        Box::pin(std::future::ready(Ok(())))
    }
    fn report<'a>(&'a self, _: &'a Report) -> Work<'a, ()> {
        unknown()
    }
}

impl migration::Departure for Absent {
    fn freeze<'a>(&'a self, _: &'a str) -> Work<'a, ()> {
        unknown()
    }
    fn thaw<'a>(&'a self, _: &'a str) -> Work<'a, ()> {
        unknown()
    }
    fn open_money(&self) -> Work<'_, bool> {
        unknown()
    }
    fn balances<'a>(&'a self, _: Side, _: &'a str) -> Work<'a, Vec<WalletBalance>> {
        unknown()
    }
    fn take_effect(&self) -> Work<'_, ()> {
        unknown()
    }
    fn export_controls<'a>(&'a self, _: &'a str) -> Work<'a, Vec<ExportControl>> {
        unknown()
    }
    fn export_file<'a>(&'a self, _: &'a str, _: &'a str) -> Work<'a, ExportFile> {
        unknown()
    }
    fn hand_over<'a>(&'a self, _: &'a str, _: &'a str, _: &'a [u8]) -> Work<'a, ()> {
        unknown()
    }
    fn confirmation<'a>(&'a self, _: &'a str) -> Work<'a, Option<String>> {
        unknown()
    }
    fn retention_ends(&self) -> Work<'_, Option<Instant>> {
        unknown()
    }
    fn still_moving(&self, _: Instant) -> Work<'_, bool> {
        unknown()
    }
    fn erase<'a>(&'a self, _: &'a str) -> Work<'a, u64> {
        unknown()
    }
}

/// What a pass leaves for staff: money of a take-over that is not cleared, and an export that is
/// late.
fn tell(alerts: &Alerts, run: &migration::Driven) {
    if !run.rests.is_empty() {
        alerts.raise("migration.openingNotCleared");
    }
    if !run.overdue.is_empty() {
        alerts.raise("migration.exportOverdue");
    }
}

pub(crate) async fn serve(
    mut common: Common,
    database: Database,
    around: Around,
    keys: &ModuleKeys,
    random: Arc<dyn Random>,
) -> Result<(), StartFault> {
    common
        .check(
            migration::Storage,
            &database,
            random.as_ref(),
            migration::QUERIES,
        )
        .await?;
    let told = Told {
        values: around.live(REGISTER, |_, chosen, _| Ok(Values::read(chosen)?))?,
        cell: common.home.cell,
    };
    let net = around.net.clone();
    let absent = Arc::new(Absent(around.alerts.clone()));
    let keys = Keys::new(&keys.mark, &keys.seal);
    let module = Arc::new(MigrationModule::new(
        Arc::new(SystemClock),
        random.clone(),
        keys.ok_or(StartFault::Keys("the keys of the module"))?,
        Arc::new(told),
        // No copy of the cell and no owner of an object can be reached: every run stops here.
        Environments::default(),
        Ports {
            desk: Arc::new(Desk(net)),
            old: absent.clone(),
            new: absent.clone(),
            launch: absent.clone(),
            departure: absent,
        },
    ));
    let alerts = around.alerts;
    common.delivers::<migration::MigrationEvent>(&database, &alerts)?;
    let jobs = common.jobs(Module::Migration, &database, &alerts, &random);
    let driver = Arc::new((module.clone(), alerts));
    let work = kit_program::jobs!(jobs, driver;
        drive => |ctx| {
            let pass = driver.0.drive(&mut ctx).await.ok()?;
            tell(&driver.1, &pass);
            Some(Step::Idle)
        };
        purge => |ctx| done(driver.0.purge(&mut ctx).await);
    );
    let offer = Offer {
        database,
        module: migration::Storage,
        service: "wallet.v1.MigrationService",
        operations: migration::OPERATIONS,
        door: move |host| migration::DbDoor(module.clone(), host),
    };
    Box::pin(common.serve(offer, random, work)).await
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test fails loudly")]

    use super::*;

    const REGISTER: &str = include_str!("../../../../registers/settings/migration.json");

    // Verifies: CFG-113.
    #[test]
    fn every_value_of_the_institution_has_its_effect() {
        let usual = Values::read(&Chosen::delivered(REGISTER).unwrap()).unwrap();
        assert_eq!((usual.history_months, usual.batch), (13, 1_000));
        let mut register: serde_json::Value = serde_json::from_str(REGISTER).unwrap();
        for row in register
            .get_mut("settings")
            .unwrap()
            .as_array_mut()
            .unwrap()
        {
            let own = match row.pointer("/keys/0").unwrap().as_str().unwrap() {
                "migration.historyMonths" => "14",
                "migration.oldCodeLifetime" => "1 month",
                "migration.fileRetention" => "91 d",
                "migration.batchSize" => "500",
                "migration.batchAttempts" => "2",
                "migration.wayBackPeriod" => "15 d",
                "migration.endNotice" => "61 d",
                "migration.hypercarePeriod" => "31 d",
                "migration.exportDeadline" => "29 d",
                _ => continue,
            };
            *row.get_mut("default").unwrap() = own.into();
        }
        let own = Values::read(&Chosen::delivered(&register.to_string()).unwrap()).unwrap();
        let wanted = Values {
            history_months: 14,
            old_code_days: own.old_code_days,
            file_days: 91,
            batch: 500,
            attempts: 2,
            way_back_days: 15,
            end_notice_days: 61,
            hypercare_days: 31,
            export_days: 29,
        };
        assert_eq!(own, wanted);
        assert!(own.old_code_days < 32 && usual.old_code_days > 700);
    }
}
