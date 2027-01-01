// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The rows and facts that the samples name, put into the database for the interface checks.

use aws_lc_rs::digest;
use kit_contract::shared::closure::{Obligation, ObligationKind};
use kit_contract::testing::{OTHER_PERSON, PERSON, STAFF};
use kit_contract::{Call, Value};
use kit_db::Cause;
use kit_ids::{ApplicationId, Clock, PartyId, SystemClock};
use onboarding::{
    BankCustomer, CheckAnswer, Identity, OnboardingApi, PutJourneyRequest, ScreenResult, op,
};

use crate::interface_sql::{DAY, Rows, hash, seal};
use crate::world::{DEVICE, MINE, OTHER_DEVICE, State, World, day, hex_of, pack};

const PHONE: &str = "+251911223344";
const OUTLET: &str = "agt_01m8qedc00e008000000000001";
const DOCUMENT: &str = "0193a9d6e00070008000000000000001";

/// What was put into place.
pub(crate) struct Staged {
    /// The time that stands for the time of the samples.
    pub(crate) at: i64,
    /// What was counted when the rows were in place.
    pub(crate) before: usize,
}

const TABLES: [&str; 16] = [
    "journey",
    "application",
    "step",
    "phone_code",
    "attempt",
    "answer",
    "verification",
    "upload_part",
    "document",
    "image_view",
    "decision",
    "closure",
    "closure_step",
    "review_approval",
    "data_review",
    "kit_outbox",
];

/// Every table of the module emptied, past the guards that refuse it.
fn emptied() -> String {
    let switch = |word: &str| {
        TABLES
            .map(|t| format!("ALTER TABLE onboarding.{t} {word} TRIGGER USER;"))
            .concat()
    };
    let all = TABLES.map(|t| format!("onboarding.{t}")).join(", ");
    format!(
        "{} TRUNCATE {all}; {} SET session_replication_role = replica;",
        switch("DISABLE"),
        switch("ENABLE")
    )
}

/// Everything that a second effect would add to. Counters of attempts are left out: two
/// requests at once each use a try.
pub(crate) fn counted(world: &World) -> usize {
    let rows = world.db.ask(
        "SELECT (SELECT coalesce(sum(version), 0) FROM onboarding.application)
            + (SELECT coalesce(sum(version), 0) FROM onboarding.closure)
            + (SELECT count(*) FROM onboarding.phone_code)
            + (SELECT count(*) FROM onboarding.answer)
            + (SELECT count(*) FROM onboarding.document)
            + (SELECT count(*) FROM onboarding.image_view)
            + (SELECT count(*) FROM onboarding.decision)
            + (SELECT count(*) FROM onboarding.review_approval)
            + (SELECT count(*) FROM onboarding.journey)
            + (SELECT count(*) FROM onboarding.kit_outbox)",
    );
    let sent = world.fake.state().codes.len();
    rows.trim().parse::<usize>().unwrap() + sent
}

const APP: &str = "app_01m8qedc00e008000000000001";
const THEIRS: &str = "app_01m8qedc00e008000000000002";
const CASE: &str = "cas_01m8qedc00e008000000000001";

fn quoted(text: &str) -> String {
    format!("'{text}'")
}

/// The number of the samples, kept as the module keeps it.
fn number() -> (&'static str, String) {
    let hash = hash("phone", PHONE.as_bytes());
    ("phone_hash", format!("'\\x{hash}'"))
}

fn party() -> (&'static str, String) {
    ("party_id", quoted(PERSON))
}

/// Situations of an application that the applicant works on.
fn collecting(rows: &mut Rows, given: &str) {
    let data = ["phone", "terms", "personal_data", "register", "face"];
    let (done, open): (&[&str], &[&str]) = match given {
        "the terms are accepted" => (&data[..2], &[]),
        "the document step is open" | "the picture is unreadable" => (&data[..4], &["document"]),
        "three checks have failed today" | "the register is down" => (&data[..3], &["register"]),
        "the country allows no minors" => (&data[..2], &["personal_data"]),
        _ => (&data[..1], &[]),
    };
    let steps = [
        "phone",
        "terms",
        "personal_data",
        "register",
        "document",
        "face",
        "screening",
        "pin",
    ];
    rows.journey("basic", "new_customer", "level1", &steps);
    let (state, mut more) = match given {
        "a code was sent" => ("started", vec![number()]),
        "the application is abandoned" => ("abandoned", vec![("version", "3".to_owned())]),
        "a party has the same identity number" => {
            ("refused", vec![("reason", quoted("duplicate"))])
        }
        "the checks have refused the applicant" => ("refused", vec![("reason", quoted("review"))]),
        "the application has expired" => ("collecting", vec![("expires_at", rows.time(-DAY))]),
        _ => ("collecting", vec![number()]),
    };
    if matches!(
        given,
        "three checks have failed today" | "the register is down" | "the picture is unreadable"
    ) {
        more.push(party());
    }
    let version = match given {
        "the terms are accepted" => Some("3"),
        _ => None,
    };
    more.extend(version.map(|v| ("version", v.to_owned())));
    rows.application(APP, "new_customer", state, &more);
    if given == "a code was sent" {
        rows.steps(APP, &[], &["phone"]);
        let id = hex_of(&ApplicationId::parse(APP).unwrap().to_bytes());
        rows.add(&format!(
            "INSERT INTO onboarding.phone_code (cause_id, application_id, device, code_hash,
                 expires_at)
             VALUES (gen_random_uuid(), '{id}', '{DEVICE}', sha256('another'),
                 now() + interval '5 min');"
        ));
    } else {
        rows.steps(APP, done, open);
    }
    if given == "three checks have failed today" {
        rows.attempt(&hash("phone", PHONE.as_bytes()), "check", 3);
    }
}

/// Situations of a case of review and its images.
fn reviewed(world: &World, rows: &mut Rows, given: &str) {
    rows.journey("basic", "new_customer", "level1", &["phone", "pin"]);
    let two = given.starts_with("the country asks for two people");
    let mut more = vec![
        party(),
        ("screening", quoted("unclear")),
        ("reason", quoted("face_unclear")),
        ("review_due_at", rows.time(2 * DAY)),
        ("queued", "true".to_owned()),
        ("two_person", two.to_string()),
    ];
    let state = match given {
        "the application is approved" => {
            more.push(("decided_by", quoted(STAFF)));
            "approved"
        }
        "the application has ended" => "refused",
        _ => "review",
    };
    rows.application(APP, "new_customer", state, &more);
    rows.steps(APP, &["phone"], &[]);
    let id = hex_of(&ApplicationId::parse(APP).unwrap().to_bytes());
    let image = [0_u8; 3];
    let sum = hex_of(digest::digest(&digest::SHA256, &image).as_ref());
    rows.add(&format!(
        "INSERT INTO onboarding.document (cause_id, id, application_id, step, kind, media,
             object_ref, hash, captured_by, delete_after)
         VALUES (gen_random_uuid(), '{DOCUMENT}', '{id}', 'face', 'selfie', 'jpeg', 'object-0',
             '\\x{sum}', 'applicant', '2027-01-01');"
    ));
    let sealed = seal(&format!("document:{DOCUMENT}"), &image);
    let mut state = world.fake.state();
    state.objects.insert("object-0".to_owned(), sealed);
    state.unmarked = true;
    if given == "the image was opened before" {
        rows.add(&format!(
            "INSERT INTO onboarding.image_view (cause_id, document_id, staff, reason)
             VALUES (gen_random_uuid(), '{DOCUMENT}', '{STAFF}', 'review');"
        ));
    }
}

fn bank(world: &World, rows: &mut Rows, given: &str) {
    rows.journey("link", "link_customer", "level2", &["phone", "terms"]);
    let customer = |reference: &str| BankCustomer {
        reference: reference.to_owned(),
        phone: PHONE.to_owned(),
        identity: Identity {
            number: "0000000001".to_owned(),
            name: "Test Person".to_owned(),
            date_of_birth: "1990-01-01".to_owned(),
        },
        data_class: "full".to_owned(),
    };
    let mut state = world.fake.state();
    state.bank = vec![customer("c1")];
    if given == "two bank customers share the number" {
        state.bank.push(customer("c2"));
    }
    state.bank_code = Some("123456".to_owned());
    drop(state);
    if given == "the person is linked" {
        let more = [
            party(),
            number(),
            ("bank_hash", format!("'\\x{}'", hash("bank", b"c1"))),
            ("screening", quoted("clear")),
            ("level_set", "true".to_owned()),
        ];
        rows.application(APP, "link_customer", "completed", &more);
        rows.steps(APP, &["phone", "terms"], &[]);
    }
}

fn upgrade(world: &World, rows: &mut Rows, given: &str) {
    rows.journey("upgrade", "upgrade", "level2", &["phone", "document"]);
    if given == "the level is held already" {
        let party = PartyId::parse(PERSON).unwrap();
        world.fake.state().levels.insert(party, "level1".to_owned());
    }
    if given == "an upgrade is open" {
        rows.application(APP, "upgrade", "collecting", &[party()]);
        rows.steps(APP, &["phone"], &[]);
    }
}

fn closing(world: &World, rows: &mut Rows, given: &str) {
    match given {
        "a closing waits" => rows.closure(CASE, PERSON, "waiting"),
        "the closing is cancelled" => rows.closure(CASE, PERSON, "cancelled"),
        "a wallet has a balance" => {
            world.fake.state().obligations = vec![Obligation {
                kind: ObligationKind::Balance,
                reference: Some(
                    kit_contract::EntityRef::parse("wal_01m8qedc00e008000000000001").unwrap(),
                ),
                action: kit_contract::Code::parse("send_money").unwrap(),
            }];
        }
        _ => {}
    }
}

/// What is another person's in the samples that name it.
fn theirs(rows: &mut Rows, request: &str) {
    if request.contains(THEIRS) {
        let more = [
            ("device", quoted(OTHER_DEVICE)),
            ("party_id", quoted(OTHER_PERSON)),
        ];
        rows.application(THEIRS, "new_customer", "collecting", &more);
    }
    if request.contains("cas_01m8qedc00e008000000000002") {
        rows.closure("cas_01m8qedc00e008000000000002", OTHER_PERSON, "waiting");
    }
}

fn facts(world: &World) {
    let mut pack = pack();
    "ET".clone_into(&mut pack.country);
    pack.today = day("2026-12-01");
    for rule in &mut pack.journeys {
        if rule.kind == "new_customer" {
            rule.mandatory = vec!["phone".to_owned(), "terms".to_owned()];
        }
    }
    let mut state = world.fake.state();
    *state = State::default();
    state.pack = Some(pack);
    state.certified = true;
    state.rating_high = Some(false);
    state.delete_after = Some(day("2027-01-01"));
    state.outlet = Some(OUTLET.to_owned());
}

/// Puts the database back and into the situation of the sample.
pub(crate) async fn prepare(
    world: &World,
    given: &str,
    operation: &str,
    call: &Call,
    request: &Value,
) -> Staged {
    facts(world);
    let at = SystemClock.now().unix_millis();
    let mut rows = Rows { sql: emptied(), at };
    situation(world, &mut rows, given, operation, call);
    theirs(&mut rows, &request.to_string());
    if operation == "GetMeasures" {
        // The month of the sample, and not the month in which the test runs.
        rows.add("UPDATE onboarding.application SET created_at = '2026-12-15T12:00:00Z';");
    }
    let _ = world.db.ask(&rows.sql);
    acted(world, given, call, request).await;
    Staged {
        at,
        before: counted(world),
    }
}

fn situation(world: &World, rows: &mut Rows, given: &str, operation: &str, call: &Call) {
    let listed = ["phone", "language", "terms"];
    match (operation, given) {
        ("PutJourney", _) => {}
        ("OpenImage" | "DecideApplication" | "ListApplications", _) => reviewed(world, rows, given),
        ("LinkCustomer", _) => bank(world, rows, given),
        ("GetStanding", "an agent has applied") => {
            rows.journey("basic", "agent", "level1", &["phone", "terms"]);
            let more = [party(), ("acting_party", quoted(OTHER_PERSON))];
            rows.application(APP, "agent", "collecting", &more);
        }
        ("ApproveDataReview", "a review of the data is due") => rows.add(&format!(
            "INSERT INTO onboarding.data_review (cause_id, id, party_id, since, due_on, state)
             VALUES (gen_random_uuid(), gen_random_uuid(), '{PERSON}', '2025-01-01',
                 '2026-01-01', 'scheduled');"
        )),
        ("StartUpgrade", _) => upgrade(world, rows, given),
        ("RequestClosure" | "GetClosure" | "CancelClosure" | "ListClosures", _) => {
            closing(world, rows, given);
        }
        ("GetRequirements" | "ListJourneys" | "Start", "") => {
            rows.journey("basic", "new_customer", "level1", &listed);
        }
        ("Start", "an application of the number is open") => {
            rows.journey("basic", "new_customer", "level1", &listed);
            rows.application(APP, "new_customer", "started", &[number()]);
            rows.steps(APP, &[], &["phone"]);
        }
        ("Start", _) => rows.journey("basic", "new_customer", "level1", &listed),
        ("StartAssisted", _) => {
            rows.journey("basic", "new_customer", "level1", &listed);
            if given == "an application of the number is open" {
                rows.application(APP, "new_customer", "started", &[number()]);
            }
            if given.starts_with("the agent has made all") {
                let by = call.principal().name();
                rows.attempt(&hash("assisted", by.as_bytes()), "assisted", 2);
            }
        }
        _ => {
            collecting(rows, given);
            let mut state = world.fake.state();
            if given == "the register is down" {
                state.answers.insert("register", CheckAnswer::Unavailable);
            }
            if given == "the country allows no minors" {
                state.pack.as_mut().unwrap().minor = None;
            }
            state.screen = Some(ScreenResult::Clear);
        }
    }
}

/// Situations that only the module itself brings about.
async fn acted(world: &World, given: &str, call: &Call, request: &Value) {
    if given == "the number has had all codes of the day" {
        for _ in 0..5 {
            world.start(MINE, PHONE).await.unwrap();
        }
    }
    // "Sent again": the same call, with the same key, was made before.
    if given == "the journey is stored" {
        let admitted = kit_contract::Admitted::<op::PutJourney>::check(call).unwrap();
        let request = <PutJourneyRequest as kit_contract::Wire>::accept(request.clone()).unwrap();
        let module = &world.module;
        let mut context = world.context();
        context
            .transaction_boxed(Cause::operation("onboarding.PutJourney"), |tx| {
                let (admitted, request) = (&admitted, request.clone());
                Box::pin(async move {
                    module.put_journey(tx, admitted, request).await.unwrap();
                    Ok::<_, crate::world::Stop>(())
                })
            })
            .await
            .unwrap();
    }
}
