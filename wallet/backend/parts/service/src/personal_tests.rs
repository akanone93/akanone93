// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The way of a part, from the event of `consent` to the file and its end.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "a test may stop at a broken answer"
)]

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use kit_contract::{PartAnswer, PartFile, PersonalData, PersonalParts};
use kit_db::Context;
use kit_ids::PartyId;
use serde_json::json;

use super::*;

const COPY: &str = "CONSENT_REQUEST_TYPE_COPY";
const DELETION: &str = "CONSENT_REQUEST_TYPE_DELETION";

/// The record of a module, held in memory.
#[derive(Default)]
struct Records(Mutex<BTreeMap<String, PartFile>>);

impl PersonalData for Records {
    fn personal_part<'a>(
        &'a self,
        _: &'a mut Context,
        _: PartyId,
    ) -> Pin<Box<dyn Future<Output = Option<Value>> + Send + 'a>> {
        Box::pin(async { Some(json!({"rows": ["mine"]})) })
    }
}

impl PersonalParts for Records {
    fn part_file<'a>(
        &'a self,
        _: &'a mut Context,
        request: &'a str,
        _: PartyId,
        fresh: &'a str,
    ) -> PartAnswer<'a, PartFile> {
        Box::pin(async move {
            let mut rows = self.0.lock().unwrap();
            let row = rows.entry(request.to_owned()).or_insert_with(|| PartFile {
                reference: fresh.to_owned(),
                stored: false,
                removed: false,
            });
            Some(row.clone())
        })
    }
    fn part_standing<'a>(
        &'a self,
        _: &'a mut Context,
        request: &'a str,
    ) -> PartAnswer<'a, Option<String>> {
        Box::pin(async move {
            let rows = self.0.lock().unwrap();
            let row = rows.get(request).filter(|row| !row.removed);
            Some(row.map(|row| row.reference.clone()))
        })
    }
    fn part_marked<'a>(
        &'a self,
        _: &'a mut Context,
        request: &'a str,
        gone: bool,
    ) -> PartAnswer<'a, ()> {
        Box::pin(async move {
            let mut rows = self.0.lock().unwrap();
            let row = rows.get_mut(request)?;
            if gone {
                row.removed = true;
            } else {
                row.stored = true;
            }
            Some(())
        })
    }
    fn part_closed<'a>(
        &'a self,
        _: &'a mut Context,
        request: &'a str,
        _: PartyId,
    ) -> PartAnswer<'a, ()> {
        Box::pin(async move {
            let mut rows = self.0.lock().unwrap();
            rows.entry(request.to_owned()).or_insert_with(|| PartFile {
                reference: "0".repeat(32),
                stored: false,
                removed: true,
            });
            Some(())
        })
    }
}

/// `consent`, which may be away.
#[derive(Default)]
struct Consent {
    away: Mutex<bool>,
    taken: Mutex<Vec<Value>>,
}

impl Takes for Consent {
    fn take<'a>(
        &'a self,
        _: &'a kit_contract::UuidText,
        body: Value,
    ) -> Pin<Box<dyn Future<Output = Option<Value>> + Send + 'a>> {
        Box::pin(async move {
            if *self.away.lock().unwrap() {
                return None;
            }
            let answer = json!({"requestId": body["requestId"]});
            self.taken.lock().unwrap().push(body);
            Some(answer)
        })
    }
}

fn parts(consent: &Arc<Consent>, stored: &Arc<Stored>) -> Parts {
    let rules: Rules = Arc::new(|| {
        let table = json!({"table": [{"class": "sensitive", "use": "store",
            "place": "XT", "basis": "Law", "evidence": "L1"}]});
        let table = Residency::of_document(&table).unwrap();
        (CalendarDate::parse("2027-01-02").unwrap(), table)
    });
    Parts {
        consent: consent.clone(),
        stored: Some(stored.clone()),
        rules,
        alerts: kit_program::alerts::Alerts::new(
            kit_contract::Module::Messages,
            "ins_01jv000000e008000000000001".parse().unwrap(),
            Arc::new(kit_ids::SystemRandom),
            Arc::new(kit_telemetry::Buffer::new(10)),
        ),
    }
}

// Verifies: CNS-045, CNS-046, CNS-047.
#[tokio::test]
async fn a_copy_is_stored_and_delivered_once_and_a_deletion_never_makes_one() {
    let db = kit_testdb::TestDb::new(&[]).await;
    let context = &mut db.context("public", "stf_1");
    let (consent, stored) = (
        Arc::new(Consent::default()),
        Arc::new(crate::files::in_memory()),
    );
    let (way, records) = (parts(&consent, &stored), Records::default());
    let party: PartyId = "pty_01jv000000e008000000000001".parse().unwrap();
    let file = async |reference: &str, request: &str| {
        let owner = format!("{request}/{party}");
        stored.fetch_of(reference, &owner, |_| {}).await
    };

    // A deletion is reported as failed and an unknown kind is not taken over: no file.
    let request = "01900000-0000-7000-8000-000000000001";
    let done = way.requested(context, "x", &records, DELETION, request, party);
    assert_eq!(done.await, Some(()));
    let done = way.requested(context, "x", &records, "", request, party);
    assert_eq!(done.await, None);
    assert!(records.0.lock().unwrap().is_empty());
    let taken = consent.taken.lock().unwrap().clone();
    assert_eq!(taken.len(), 1);
    assert_eq!(taken[0]["state"], "CONSENT_PART_STATE_FAILED");
    assert!(taken[0].get("partRef").is_none());

    // A stop between the store and `consent` leaves the event; the repeat delivers one file.
    let request = "01900000-0000-7000-8000-000000000002";
    *consent.away.lock().unwrap() = true;
    let done = way.requested(context, "x", &records, COPY, request, party);
    assert_eq!(done.await, None);
    *consent.away.lock().unwrap() = false;
    for _ in 0..2 {
        let done = way.requested(context, "x", &records, COPY, request, party);
        assert_eq!(done.await, Some(()));
    }
    let taken = consent.taken.lock().unwrap().clone();
    let reference = taken[1]["partRef"].as_str().unwrap().to_owned();
    assert_eq!(taken[2]["partRef"].as_str(), Some(&*reference));
    assert_eq!(taken[1]["state"], "CONSENT_PART_STATE_DELIVERED");
    assert!(file(&reference, request).await.is_some());

    // The end of the request takes the file, and a late question stores nothing.
    for _ in 0..2 {
        assert_eq!(
            way.forget(context, &records, request, party).await,
            Some(())
        );
    }
    assert!(file(&reference, request).await.is_none());
    let late = "01900000-0000-7000-8000-000000000003";
    assert_eq!(way.forget(context, &records, late, party).await, Some(()));
    for request in [request, late] {
        let done = way.requested(context, "x", &records, COPY, request, party);
        assert_eq!(done.await, Some(()));
    }
    assert_eq!(consent.taken.lock().unwrap().len(), 3);
}
