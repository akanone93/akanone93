// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Exports, bulk actions and the counter of a branch: size, owner, time and second person.

use std::fmt::Write as _;

use kit_contract::{Base64, Code, EntityRef, Hash, UuidText};
use kit_ids::PartyId;
use operations::{
    ApproveBulkRequest, DownloadExportRequest, HelpFact, OpenCustomerRequest, OpsApi,
    OpsViewReason, PrepareActionRequest, PrepareBulkRequest, RequestExportRequest, SystemValue, op,
};

use crate::parts::BULK_FILE;
use crate::world::{CHANGE, ME, OTHER, PARTY, World, mark, staff, twice};

fn export_request() -> RequestExportRequest {
    RequestExportRequest {
        kind: Code::parse("sample").unwrap(),
        filters: Vec::new(),
        reason: Code::parse("sample").unwrap(),
        personal_columns: false,
        change_id: None,
    }
}

async fn request(world: &World, request: RequestExportRequest) -> Result<UuidText, String> {
    let admitted = staff::<op::RequestExport>(ME, &["wallet.ops.export"]);
    let mut context = world.context();
    let answer = world
        .module
        .request_export(&mut context, &admitted, request)
        .await;
    answer
        .map(|a| a.export.export_id)
        .map_err(|halt| format!("{halt:?}"))
}

async fn download(world: &World, person: &str, id: &UuidText) -> Result<(), String> {
    let admitted = staff::<op::DownloadExport>(person, &["wallet.ops.export"]);
    let request = DownloadExportRequest {
        export_id: id.clone(),
        reason: Code::parse("sample").unwrap(),
    };
    let module = &world.module;
    let mut context = world.context();
    let done = context
        .transaction_boxed(kit_db::Cause::operation("ops.DownloadExport"), |tx| {
            let (admitted, request) = (&admitted, request.clone());
            Box::pin(async move {
                let answer = module.download_export(tx, admitted, request).await;
                answer.map(|_| ()).map_err(|r| Stop(format!("{r:?}")))
            })
        })
        .await;
    done.map_err(|stop| stop.0)
}

struct Stop(String);

impl From<kit_db::DbError> for Stop {
    fn from(error: kit_db::DbError) -> Self {
        Self(format!("{error:?}"))
    }
}

/// The file that is kept, opened with the seal of the tests.
fn kept_file(world: &World) -> String {
    let sealed = world
        .db
        .ask("SELECT encode(substring(sealed FROM 17), 'hex') FROM operations.export");
    let plain: Vec<u8> = (0..sealed.trim().len() / 2)
        .map(|at| u8::from_str_radix(&sealed.trim()[2 * at..2 * at + 2], 16).unwrap() ^ 0x5a)
        .collect();
    String::from_utf8(plain).unwrap()
}

// Verifies: OPS-100.
#[tokio::test]
async fn personal_columns_ask_for_the_right_to_the_data_of_people_too() {
    let world = World::new().await;
    // Signed by two, but without the right to the data of people; then with both.
    let mut signed = export_request();
    signed.personal_columns = true;
    signed.change_id = kit_ids::StaffChangeId::parse(CHANGE).ok();
    for (rights, opens) in [
        (&["wallet.ops.export"][..], false),
        (&["wallet.ops.export", "wallet.party.export"][..], true),
    ] {
        let admitted = twice::<op::RequestExport>(ME, rights);
        let mut context = world.context();
        let done = world
            .module
            .request_export(&mut context, &admitted, signed.clone())
            .await;
        assert_eq!(done.is_ok(), opens, "{rights:?} {done:?}");
    }
    // With both rights, but signed by one person only.
    let rights = ["wallet.ops.export", "wallet.party.export"];
    let admitted = staff::<op::RequestExport>(ME, &rights);
    let mut context = world.context();
    let asked = world
        .module
        .request_export(&mut context, &admitted, signed)
        .await;
    assert!(format!("{asked:?}").contains("WLT-0012"), "{asked:?}");
}

// Verifies: OPS-100, OPS-101, OPS-102.
// Example: OPS-102/a.
#[tokio::test]
async fn an_export_is_bounded_and_leaves_only_to_its_owner_in_time() {
    let world = World::new().await;
    *world.others.sheet.lock().unwrap() = Some(4);
    assert!(request(&world, export_request()).await.is_err());
    *world.others.sheet.lock().unwrap() = None;
    let mut personal = export_request();
    personal.personal_columns = true;
    assert!(request(&world, personal).await.is_err());
    let mut audit = export_request();
    audit.kind = Code::parse("audit").unwrap();
    assert!(request(&world, audit).await.is_err());
    let id = request(&world, export_request()).await.unwrap();
    // The file that is kept, read back: watermarked, and no cell begins a formula.
    let plain = kept_file(&world);
    assert!(plain.starts_with(&format!("\"exported_by\",\"{ME}\"")));
    assert!(plain.contains("\"'=HYPERLINK(\"\"x\"\")\""), "{plain}");
    assert!(download(&world, OTHER, &id).await.is_err());
    download(&world, ME, &id).await.unwrap();
    let late = "UPDATE operations.export SET expires_at = now() - interval '1 hour'";
    world
        .db
        .psql(
            "postgres",
            &[
                "ALTER TABLE operations.export DISABLE TRIGGER USER",
                late,
                "ALTER TABLE operations.export ENABLE TRIGGER USER",
            ],
        )
        .unwrap();
    let refused = download(&world, ME, &id).await.unwrap_err();
    assert!(refused.contains("WLT-2518"), "{refused}");
    let mut context = world.context();
    world.module.tick(&mut context).await.unwrap();
    let audited = "SELECT count(*) FROM operations.audit WHERE result = 'WLT-2518'";
    assert_eq!(world.db.ask(audited), "2");
    let kept = "SELECT count(*) FROM operations.export WHERE sealed IS NOT NULL";
    assert_eq!(world.db.ask(kept), "0");
}

// Verifies: OPS-103, OPS-104.
// Example: OPS-104/a.
#[tokio::test]
async fn a_bulk_action_is_checked_whole_and_applies_each_row_once() {
    let world = World::new().await;
    *world.others.role.lock().unwrap() = Some("support_agent");
    let mut digest = String::new();
    for byte in mark(BULK_FILE) {
        write!(digest, "{byte:02x}").unwrap();
    }
    let admitted = staff::<op::PrepareBulk>(ME, &["wallet.ops.bulk"]);
    let request = PrepareBulkRequest {
        action: Code::parse("identity.UnblockAccess").unwrap(),
        file: EntityRef::parse("mov_01m8qedc00e008000000000001").unwrap(),
        file_hash: Hash::parse(&"0".repeat(64)).unwrap(),
        reason: Code::parse("sample").unwrap(),
    };
    let mut context = world.context();
    let changed = world
        .module
        .prepare_bulk(&mut context, &admitted, request.clone())
        .await;
    assert!(changed.is_err(), "another file than the one named");
    let admitted = staff::<op::PrepareBulk>(ME, &["wallet.ops.bulk"]);
    let request = PrepareBulkRequest {
        file_hash: Hash::parse(&digest).unwrap(),
        ..request
    };
    let made = world
        .module
        .prepare_bulk(&mut context, &admitted, request)
        .await
        .unwrap()
        .bulk;
    let approve = |person: &'static str| {
        let admitted = twice::<op::ApproveBulk>(person, &["wallet.ops.export.approve"]);
        let request = ApproveBulkRequest {
            bulk_id: made.bulk_id.clone(),
            change_id: kit_ids::StaffChangeId::parse(CHANGE).unwrap(),
            reason: Code::parse("sample").unwrap(),
        };
        (admitted, request)
    };
    *world.others.role.lock().unwrap() = Some("support_lead");
    let (admitted, request) = approve(ME);
    let own = world
        .module
        .approve_bulk(&mut context, &admitted, request)
        .await;
    assert!(own.is_err(), "the maker approves");
    // The approver is linked to a customer of one line.
    crate::interface::seed(
        &world,
        &[format!(
            "INSERT INTO operations.staff_link (id, person_id, party_id, kind, unit, from_at)
         VALUES (gen_random_uuid(), '{OTHER}', '{PARTY}', 'own', 'south', now())"
        )],
    );
    let (admitted, request) = approve(OTHER);
    let closed = world
        .module
        .approve_bulk(&mut context, &admitted, request)
        .await;
    assert!(closed.is_err(), "a line that the person may not touch");
    assert!(world.others.asked.lock().unwrap().is_empty());
    *world.others.lost.lock().unwrap() = 1;
    let third = "stf_01m8qedc00e008000000000005";
    let (admitted, request) = approve(third);
    let answer = world
        .module
        .approve_bulk(&mut context, &admitted, request)
        .await;
    assert_eq!(answer.unwrap().bulk.done, 0);
    // The linked person cannot resume the approved work either.
    let (admitted, request) = approve(OTHER);
    let resumed = world
        .module
        .approve_bulk(&mut context, &admitted, request)
        .await;
    assert!(resumed.is_err(), "resumed with a closed line");
    assert_eq!(world.others.asked.lock().unwrap().len(), 1);
    world.module.tick(&mut context).await.unwrap();
    world.module.tick(&mut context).await.unwrap();
    let asked = world.others.asked.lock().unwrap().clone();
    assert!(asked.len() == 2 && asked[0] == asked[1], "{asked:?}");
    let state = "SELECT state FROM operations.bulk";
    assert_eq!(world.db.ask(state), "done");
    for statement in [
        "UPDATE operations.bulk_row SET result = 'pending'",
        "UPDATE operations.bulk_row SET subject_id = 'x'",
        "INSERT INTO operations.bulk_row (bulk_id, line, subject_id, party_id)
         SELECT id, 1, 'x', 'y' FROM operations.bulk",
    ] {
        assert!(
            crate::queue::write_as_the_module(&world, statement).is_err(),
            "{statement}"
        );
    }
}

// Verifies: OPS-105, OPS-106.
// Example: OPS-105/a.
#[tokio::test]
async fn assisted_service_needs_the_customer_present() {
    let world = World::new().await;
    *world.others.role.lock().unwrap() = Some("support_lead");
    *world.others.counter.lock().unwrap() = true;
    let mut context = world.context();
    let admitted = staff::<op::OpenCustomer>(ME, &["wallet.ops.view"]);
    let open = OpenCustomerRequest {
        party_id: PartyId::parse(PARTY).unwrap(),
        reason: OpsViewReason::Call,
        subject_id: None,
    };
    let view = world
        .module
        .open_customer(&mut context, &admitted, open)
        .await
        .unwrap()
        .view;
    let admitted = staff::<op::PrepareAction>(ME, &["wallet.ops.action.prepare"]);
    let request = PrepareActionRequest {
        action: Code::parse("party.ChangePhone").unwrap(),
        subject_id: EntityRef::parse(PARTY).unwrap(),
        reason: Code::parse("sample").unwrap(),
        content: Base64::parse("c2FtcGxl").unwrap(),
        idempotency: UuidText::parse("00000000-0000-4000-8000-0000000000aa").unwrap(),
        view_id: Some(view.view_id),
        item_id: None,
    };
    let refused = world
        .module
        .prepare_action(&mut context, &admitted, request)
        .await;
    let refused = format!("{:?}", refused.unwrap_err());
    assert!(refused.contains("WLT-2519"), "{refused}");
}

fn help_request() -> RequestExportRequest {
    let mut wanted = export_request();
    wanted.kind = Code::parse("help").unwrap();
    wanted.change_id = kit_ids::StaffChangeId::parse(CHANGE).ok();
    wanted
}

async fn released(world: &World, wanted: RequestExportRequest) -> Result<UuidText, String> {
    let admitted = twice::<op::RequestExport>(ME, &["wallet.ops.export"]);
    let mut context = world.context();
    let asked = world.module.request_export(&mut context, &admitted, wanted);
    let asked = asked.await.map(|a| a.export.export_id);
    asked.map_err(|halt| format!("{halt:?}"))
}

// Verifies: OPS-112 (S).
#[tokio::test]
async fn the_package_for_the_maker_needs_two_and_holds_nothing_of_a_person() {
    let world = World::new().await;
    *world.others.max_rows.lock().unwrap() = Some(100);
    // One person alone, or two who name no signed change, get nothing.
    let alone = request(&world, help_request()).await.unwrap_err();
    assert!(alone.contains("WLT-0012"), "{alone}");
    let mut open = help_request();
    open.change_id = None;
    let open = released(&world, open).await.unwrap_err();
    assert!(open.contains("WLT-0012"), "{open}");
    // Neither a personal column nor a filter widens it.
    let mut wider = help_request();
    wider.personal_columns = true;
    assert!(released(&world, wider).await.is_err());
    let mut wider = help_request();
    wider.filters = vec![Code::parse(PARTY).unwrap()];
    assert!(released(&world, wider).await.is_err());
    assert_eq!(world.db.ask("SELECT count(*) FROM operations.export"), "0");

    let code = |text: &str| Code::parse(text).unwrap();
    let event = "evt_01m8qedc00e008000000000001";
    // What a careless or hostile part could put into a word or an ID.
    let bad = ["n_555123", "a/5512/34", "id_407188"];
    let shown = |name: &str, job: Option<&str>| SystemValue {
        name: code(name),
        state: code("failed"),
        job: job.map(|id| EntityRef::parse(id).unwrap()),
    };
    let mut pages = vec![
        shown("event.delivery", Some(event)),
        shown("night", Some(PARTY)),
    ];
    pages.extend(bad.map(|name| shown(name, None)));
    *world.others.shown.lock().unwrap() = pages;
    let part = code("ledger");
    *world.others.facts.lock().unwrap() = vec![
        HelpFact::Version {
            part: part.clone(),
            version: [1, 4, 2],
        },
        HelpFact::Settings {
            part: code("n911002"),
            digest: [0xab; 32],
        },
        HelpFact::Failure {
            part,
            code: kit_errors::UnknownCode::DEADLINE_EXCEEDED.code(),
            trace: [7; 16],
            at: kit_ids::Instant::from_unix_millis(1_000).unwrap(),
        },
    ];
    let id = released(&world, help_request()).await.unwrap();
    let file = kept_file(&world);
    let digest = "ab".repeat(32);
    for line in [
        "\"version\",\"ledger\",\"1.4.2\",\"\",\"\"".to_owned(),
        format!("\"settings\",\"withheld\",\"{digest}\",\"\",\"\""),
        format!(
            "\"failure\",\"ledger\",\"WLT-0011\",\"{}\",\"1000\"",
            "07".repeat(16)
        ),
        format!("\"failed_events\",\"event.delivery\",\"failed\",\"{event}\""),
        "\"schedules\",\"night\",\"failed\",\"withheld\"".to_owned(),
    ] {
        assert!(file.contains(&line), "{line}\n{file}");
    }
    for value in bad.into_iter().chain([PARTY, "n911002"]) {
        assert!(!file.contains(value), "{value}");
    }
    // Only who asked for it takes it out.
    assert!(download(&world, OTHER, &id).await.is_err());
    download(&world, ME, &id).await.unwrap();
}

// Verifies: OPS-112 (S).
#[tokio::test]
async fn a_broken_cell_still_makes_its_package() {
    let world = World::new().await;
    *world.others.max_rows.lock().unwrap() = Some(100);
    *world.others.down.lock().unwrap() = true;
    released(&world, help_request()).await.unwrap();
    let file = kept_file(&world);
    assert!(file.contains("\"version\",\"all\",\"not_known\""), "{file}");
    assert!(
        file.contains("\"proofs\",\"proofs\",\"not_known\""),
        "{file}"
    );
}
