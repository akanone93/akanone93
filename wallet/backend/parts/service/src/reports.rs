// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module `reporting`. No books, cases, staff, files or receivers are there yet: every
//! port says that it is not available, and nothing is delivered.

use crate::files::Stored;
use standing::Residency;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use kit_contract::Module;
use kit_db::Database;
use kit_ids::{BusinessDate, Clock as _, PartyId, Random, ReportId, StaffId, SystemClock};
use kit_jobs::Step;
use kit_money::{Currency, Money};
use kit_program::config::ConfigFault;
use kit_program::jobs::done;
use kit_program::part::{Common, ModuleKeys, Offer};
use kit_program::run::StartFault;
use standing::{Chosen, House, Live};

use crate::around::Around;
use crate::feeds::Feeds;
use crate::returns;
use reporting::{
    Alert, Alerts, Answer, Books, Cases, CashReport, Configuration, DayExport, Delivery, Fact,
    FileKey, Files, Outside, PseudonymKey, ReportModule, Residence, Sent, Settings, Staff,
    Statements, Suspicion, Total, Unavailable, WarehouseMode, YearlyStatement,
};

struct Absent;

fn no<'a, T: Send + 'a>() -> Answer<'a, T> {
    Box::pin(async { Err(Unavailable) })
}

impl Books for Absent {
    fn closed(&self, _: BusinessDate, _: BusinessDate) -> Answer<'_, bool> {
        no()
    }
    fn totals<'a>(
        &'a self,
        _: &'a str,
        _: BusinessDate,
        _: BusinessDate,
    ) -> Answer<'a, Vec<Total>> {
        no()
    }
    fn rows<'a>(&'a self, _: &'a str, _: BusinessDate) -> Answer<'a, Vec<Fact>> {
        no()
    }
    fn closed_after(&self, _: Option<BusinessDate>) -> Answer<'_, Vec<BusinessDate>> {
        no()
    }
    fn day_export(&self, _: BusinessDate) -> Answer<'_, DayExport> {
        no()
    }
    fn residence(&self, _: BusinessDate) -> Answer<'_, Vec<Residence>> {
        no()
    }
}

impl Cases for Absent {
    fn suspicion<'a>(&'a self, _: &'a str) -> Answer<'a, Option<Suspicion>> {
        no()
    }
    fn taken<'a>(&'a self, _: &'a str, _: ReportId) -> Answer<'a, ()> {
        no()
    }
}

impl Staff for Absent {
    fn areas(&self, _: StaffId) -> Answer<'_, Vec<String>> {
        no()
    }
    fn concerns<'a>(&'a self, _: StaffId, _: &'a [PartyId]) -> Answer<'a, bool> {
        no()
    }
    fn holds<'a>(&'a self, _: StaffId, _: &'a str) -> Answer<'a, bool> {
        no()
    }
    fn export_personal(&self, _: StaffId, _: Option<StaffId>, _: u64) -> Answer<'_, bool> {
        no()
    }
}

/// The parts of the files of runs, in the object store.
struct Kept {
    stored: Option<Arc<Stored>>,
    /// The residency table of the release in force, and its day.
    rules: Arc<Live<(House, Residency)>>,
    alerts: kit_program::alerts::Alerts,
}

impl Files for Kept {
    fn reference(&self) -> Option<String> {
        self.stored.as_ref().map(|stored| stored.reference())
    }

    fn put<'a>(&'a self, run: &'a str, reference: &'a str, bytes: Vec<u8>) -> Answer<'a, ()> {
        Box::pin(async move {
            let stored = self.stored.as_ref().ok_or(Unavailable)?;
            let rules = self.rules.now();
            let (house, table) = &*rules;
            let today = house.now(SystemClock.now()).0;
            let raise = |alert| self.alerts.raise(alert);
            let kept = stored.keep_as((reference, run), table, today, &bytes, raise);
            kept.await.ok_or(Unavailable)
        })
    }

    fn get<'a>(&'a self, run: &'a str, reference: &'a str) -> Answer<'a, Vec<u8>> {
        Box::pin(async move {
            let stored = self.stored.as_ref().ok_or(Unavailable)?;
            let raise = |alert| self.alerts.raise(alert);
            let found = stored.fetch_of(reference, run, raise).await;
            found.ok_or(Unavailable)
        })
    }

    // A download reads in the transaction of its request, where the store is not called.
    fn hand_out<'a>(&'a self, _: &'a str, _: &'a str) -> Answer<'a, Vec<u8>> {
        no()
    }

    fn remove<'a>(&'a self, reference: &'a str) -> Answer<'a, ()> {
        Box::pin(async move {
            let stored = self.stored.as_ref().ok_or(Unavailable)?;
            stored.remove(reference).await.ok_or(Unavailable)
        })
    }
}

impl Delivery for Absent {
    fn send<'a>(
        &'a self,
        _: &'a str,
        _: &'a str,
        _: &'a [u8],
    ) -> Pin<Box<dyn Future<Output = Sent> + Send + 'a>> {
        Box::pin(async { Sent::NotSent })
    }
}

impl Statements for Absent {
    fn send<'a>(&'a self, _: &'a YearlyStatement) -> Answer<'a, ()> {
        no()
    }
}

/// Alerts reach the operation of the cell by their kind alone: what a report is about and who
/// gets it stand in the report.
struct Staffed(kit_program::alerts::Alerts);

impl Alerts for Staffed {
    fn raise(&self, alert: Alert) -> Answer<'_, ()> {
        self.0.raise(match alert {
            Alert::LedgerDiffers(_) => "reporting.LedgerDiffers",
            Alert::DueSoon(_) => "reporting.DueSoon",
            Alert::Overdue(_) => "reporting.Overdue",
            Alert::NoReceipt(_) => "reporting.NoReceipt",
            Alert::GroupNoReceipt => "reporting.GroupNoReceipt",
            Alert::GlRefused(_) => "reporting.GlRefused",
            Alert::GlNoReceipt(_) => "reporting.GlNoReceipt",
            Alert::WarehouseNoReceipt(_) => "reporting.WarehouseNoReceipt",
            Alert::DataDiffers { .. } => "reporting.DataDiffers",
            Alert::EventConflict(_) => "reporting.EventConflict",
            Alert::ReportFor(..) => "reporting.ReportFor",
            Alert::ReceiverRemoved(..) => "reporting.ReceiverRemoved",
        });
        Box::pin(async { Ok(()) })
    }
}

/// The settings for the release in force, asked for with every run.
struct Told(Arc<Live<Settings>>);

impl Configuration for Told {
    fn current(&self) -> Arc<Settings> {
        self.0.now()
    }
}

/// How many days of cash count together: a week, as for the rule of `risk` on amounts that are
/// kept below the same threshold (`splitting_week`).
const CASH_DAYS: u16 = 7;

/// The report of cash, where the pack states a time for it. A threshold that it does not state
/// is zero: then all cash is reported.
fn cash(chosen: &Chosen, home: Currency) -> Option<CashReport> {
    let report_days = chosen.law_number("aml.cashReportDays")?;
    let above = |key| Money::new(home, chosen.law_amount(key).unwrap_or(0));
    let person = above("aml.cashReportThresholdPerson");
    let business = above("aml.cashReportThresholdBusiness");
    Some(CashReport {
        thresholds: vec![(person, business)],
        window_days: CASH_DAYS,
        report_days: u16::try_from(report_days).unwrap_or(0),
    })
}

fn settings(chosen: &Chosen, home: Currency) -> Result<Settings, StartFault> {
    let word = |key| chosen.word(key);
    Ok(Settings {
        cash: cash(chosen, home),
        yearly_statement: chosen.law_flag("fees.yearlyStatement") == Some(true),
        residence_reports: chosen.law_words("taxes.residenceReports"),
        freshness: chosen.span("report.freshness")?,
        file_lifetime: chosen.span("report.fileLifetime")?,
        min_group_size: chosen.count("report.minGroupSize")?,
        warehouse_mode: match word("report.warehouseMode")? {
            "daily_files" => WarehouseMode::DailyFiles,
            "stream" => WarehouseMode::Stream,
            _ => WarehouseMode::Off,
        },
        // Reports on money are kept as long as what they tell of; without a law, for ever.
        retention: chosen
            .law_number("retention.transactions")
            .map(|years| Duration::from_secs(u64::from(years).saturating_mul(366 * 86_400))),
        send_alert_after: chosen.span("report.sendAlertAfter")?,
        max_attempts: chosen.count("report.maxAttempts")?,
        concurrent_runs: chosen.count("report.concurrentRuns")?,
        ..Settings::default()
    })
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
            reporting::Storage,
            &database,
            random.as_ref(),
            reporting::QUERIES,
        )
        .await?;
    let fault = || StartFault::Keys("the keys of the module");
    let absent = Arc::new(Absent);
    let register = include_str!("../../../../registers/settings/reporting.json");
    let told = around.live_released(register, |around, chosen, release| {
        let house = House::of(&around.own, release)?;
        let plans = rulings::plans(release.all())?;
        // An entry of the country pack that no report answers is a duty that nobody does.
        if !returns::uncovered(&chosen.law_words("reporting.calendar"), &plans).is_empty() {
            around.alerts.raise("reporting.CalendarOpen");
        }
        let remind = u16::try_from(chosen.count("report.reminderBefore")?);
        let remind =
            remind.map_err(|_| ConfigFault::Invalid("report.reminderBefore", "business days"))?;
        let today = house.now(SystemClock.now()).0;
        Ok(Settings {
            definitions: rulings::reports(release.all())?,
            scheduled: returns::scheduled(&plans, today),
            calendar: returns::owed(&plans, &house, SystemClock.now(), remind),
            ..settings(chosen, house.currency)?
        })
    })?;
    let told = Arc::new(told);
    let house = around.live_released(register, |around, _, release| {
        Ok(House::of(&around.own, release)?)
    })?;
    let house = Arc::new(house);
    let rules = around.live_released(register, |around, _, release| {
        Ok((House::of(&around.own, release)?, Residency::of(release)?))
    })?;
    let files = Arc::new(Kept {
        stored: around.stored.clone(),
        rules: Arc::new(rules),
        alerts: around.alerts.clone(),
    });
    let module = Arc::new(ReportModule::new(Outside {
        clock: Arc::new(SystemClock),
        random: random.clone(),
        configuration: Arc::new(Told(told)),
        books: absent.clone(),
        cases: absent.clone(),
        staff: absent.clone(),
        files,
        delivery: absent.clone(),
        general_ledger: absent.clone(),
        warehouse: absent.clone(),
        pseudonyms: PseudonymKey::new(&keys.mark).ok_or_else(fault)?,
        statements: absent.clone(),
        alerts: Arc::new(Staffed(around.alerts.clone())),
        key: FileKey::new(&keys.seal).ok_or_else(fault)?,
    }));
    let alerts = around.alerts;
    common.delivers::<reporting::ReportEvent>(&database, &alerts)?;
    let inbox = Arc::new(Feeds {
        module: module.clone(),
        house,
        erased: crate::news::to_reporting(module.clone()),
    });
    common.receives(Module::Reporting, &database, inbox);
    let jobs = common.jobs(Module::Reporting, &database, &alerts, &random);
    let work = kit_program::jobs!(jobs, module;
        run_due => |ctx| {
            let pass = module.run_due(&mut ctx).await.ok()?;
            // A step that failed did not stop the others, and the job was not well.
            pass.faults.is_empty().then_some(Step::Idle)
        };
        expire => |ctx| done(module.expire(&mut ctx).await);
        schedule => |ctx| {
            // A run that was refused is a duty that nobody does.
            (module.schedule(&mut ctx).await.ok()? == 0).then_some(Step::Idle)
        };
        watch => |ctx| done(Box::pin(module.watch(&mut ctx)).await);
    );
    let offer = Offer {
        database,
        module: reporting::Storage,
        service: "wallet.v1.ReportService",
        operations: reporting::OPERATIONS,
        door: move |host| reporting::DbDoor(module.clone(), host),
    };
    Box::pin(common.serve(offer, random, work)).await
}
