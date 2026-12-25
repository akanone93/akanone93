// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module `reporting`. No books, cases, staff, files or receivers are there yet: every
//! port says that it is not available, and nothing is delivered.

use std::pin::Pin;
use std::sync::Arc;

use kit_db::Database;
use kit_ids::{BusinessDate, PartyId, Random, ReportId, StaffId, SystemClock};
use kit_program::part::{Common, Offer};
use kit_program::run::StartFault;
use reporting::{
    Alert, Alerts, Answer, Books, Cases, DayExport, Delivery, Fact, FileKey, Files, Outside,
    PseudonymKey, ReportModule, Residence, Sent, Settings, Staff, Suspicion, Total, Unavailable,
};

use crate::setup::ModuleKeys;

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

impl Files for Absent {
    fn put<'a>(&'a self, _: &'a str, _: u32, _: Vec<u8>) -> Answer<'a, ()> {
        no()
    }
    fn get<'a>(&'a self, _: &'a str, _: u32) -> Answer<'a, Vec<u8>> {
        no()
    }
    fn remove<'a>(&'a self, _: &'a str, _: u32) -> Answer<'a, ()> {
        no()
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

impl Alerts for Absent {
    fn raise(&self, _: Alert) -> Answer<'_, ()> {
        no()
    }
}

pub(crate) async fn serve(
    common: Common,
    database: Database,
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
    let module = Arc::new(ReportModule::new(Outside {
        clock: Arc::new(SystemClock),
        random: random.clone(),
        configuration: Arc::new(Arc::new(Settings::default())),
        books: absent.clone(),
        cases: absent.clone(),
        staff: absent.clone(),
        files: absent.clone(),
        delivery: absent.clone(),
        general_ledger: absent.clone(),
        warehouse: absent.clone(),
        pseudonyms: PseudonymKey::new(&keys.mark).ok_or_else(fault)?,
        alerts: absent,
        key: FileKey::new(&keys.seal).ok_or_else(fault)?,
    }));
    let offer = Offer {
        database,
        module: reporting::Storage,
        service: "wallet.v1.ReportService",
        operations: reporting::OPERATIONS,
        door: move |host| reporting::DbDoor(module.clone(), host),
    };
    common.serve(offer, random, std::future::pending()).await
}
