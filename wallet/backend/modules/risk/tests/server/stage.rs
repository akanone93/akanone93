// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The situations of the samples of the interface, with their IDs, on a real database. A
//! row is written behind the back of its guard where only time or other parts would bring it.

use std::fmt::Write as _;
use std::sync::Arc;

use kit_contract::testing::{OTHER_STAFF, PERSON, STAFF};
use kit_ids::{Clock, FixedClock, Instant, SystemClock};
use risk::{Person, RuleVersion, ScreenAnswer};
use serde_json::Value;

use crate::faults::{PAYEE, hold_large};
use crate::interface::{Staged, changes};
use crate::world::{OTHER, PARTY, World, rule};

pub(crate) const FIRST_MOMENT: &str = "2026-12-01T09:15:04.120Z";
pub(crate) const NEXT_MOMENT: &str = "2026-12-02T09:15:04.120Z";
pub(crate) const FIRST_STAFF: &str = "stf_01m8qedc00e008000000000001";
pub(crate) const SECOND_STAFF: &str = "stf_01m8qedc00e008000000000002";

/// The co-signer that the checks use, and a member of staff with links.
const CO_SIGNER: &str = "stf_01jv000000e00800000000000k";
const LINKED: &str = "stf_01jv000000e00800000000000m";

/// Who stands for the two persons of the staff of the samples of one operation.
pub(crate) struct Names {
    pub(crate) first: &'static str,
    pub(crate) second: &'static str,
}

impl Names {
    pub(crate) fn of(operation: &str) -> Self {
        let (first, second) = match operation {
            // The sample's second person is the one who confirms: the caller.
            "ConfirmListEntry" => (CO_SIGNER, STAFF),
            // Links are about somebody who neither signs nor works on the cases.
            "CheckStaffLink" | "PutStaffLink" | "ListStaffLinks" => (LINKED, CO_SIGNER),
            "AssignCase" => (STAFF, OTHER_STAFF),
            _ => (STAFF, CO_SIGNER),
        };
        Self { first, second }
    }
}

const MOVEMENT: &str = "mov_01m8qedc00e008000000000001";
const REPORT: &str = "frp_01m8qedc00e008000000000001";

/// The UUID that the ID of a case or a version has in the database.
fn uuid(id: &str) -> String {
    let bytes = match id.split_once('_') {
        Some(("cas", _)) => kit_ids::CaseId::parse(id).unwrap().to_bytes(),
        _ => kit_ids::ConfigVersionId::parse(id).unwrap().to_bytes(),
    };
    format!("{:032x}", u128::from_be_bytes(bytes))
}

fn sample(end: u32) -> String {
    format!("00000000-0000-4000-8000-{end:012}")
}

fn case(end: u32) -> String {
    format!("cas_01m8qedc00e00800000000000{end}")
}

fn rules_of(given: &str) -> Vec<String> {
    let when = r#"{"field":"amount","operator":"at_least","value":1000}"#;
    let ask = r#""decision":"challenge","approval_level":"approve_plus","warning":"remote_access""#;
    match given {
        "a rule asks for a confirmation" => vec![rule("confirm", when, ask, 10)],
        _ => vec![hold_large()],
    }
}

/// The version that a trial and a silent run are asked about.
fn version(given: &str) -> RuleVersion {
    let amount = r#"{"field":"amount","operator":"at_least","value":10000}"#;
    let text = r#"{"expression":"amount > 1"}"#;
    let when = match given {
        "a rule of the version holds an expression" => text,
        _ => amount,
    };
    let held = rule("takeover_device_sim", when, r#""decision":"hold""#, 800);
    RuleVersion {
        rules: format!("[{held}]"),
        mandatory: "[]".to_owned(),
        checked: true,
    }
}

fn hash(rules: &str) -> String {
    let digest = aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256, rules.as_bytes());
    let mut text = String::new();
    for byte in digest.as_ref() {
        write!(text, "{byte:02x}").unwrap();
    }
    text
}

/// The situation of this name, with every ID that the samples name.
pub(crate) async fn situation(given: &str) -> Staged {
    let now = SystemClock.now().unix_millis() - 1_000;
    let first = Instant::from_unix_millis(now).unwrap();
    let next = Instant::from_unix_millis(now + 86_400_000).unwrap();
    let moments = [first.to_string(), next.to_string()];
    let clock = Arc::new(FixedClock::new(first));
    let world = World::timed(&rules_of(given), clock).await;
    around(&world, given);
    let at = Moments(&moments);
    cases(&world, given, &at);
    decisions(&world);
    lists(&world, given, &at);
    screenings(&world, given);
    others(&world, given, &at);
    let changes = changes(&world);
    Staged {
        world: Arc::new(world),
        moments,
        changes,
    }
}

struct Moments<'a>(&'a [String; 2]);

/// What the other parts answer.
fn around(world: &World, given: &str) {
    let around = &world.around;
    *around.lenient.lock().unwrap() = true;
    {
        let mut settings = around.settings.lock().unwrap();
        settings.release_limit = Some(5_000);
        settings.keeping.on = true;
        // A payment to the country of the samples needs no screening.
        if given.starts_with("a rule ") || given.starts_with("the signal store") {
            "XA".clone_into(&mut settings.home_country);
        }
        if given == "the signal store does not answer in time" {
            settings.decision_deadline_ms = 0;
        }
    }
    *around.reporter.lock().unwrap() = Some(PARTY.to_owned());
    let receiver = (given != "the receiver is a shop").then(|| PAYEE.to_owned());
    *around.receiver.lock().unwrap() = receiver;
    *around.no_files.lock().unwrap() = given == "the file holds harmful content";
    *around.version.lock().unwrap() = Some(version(given));
    *around.answer.lock().unwrap() = Some(ScreenAnswer {
        list_versions: vec!["sanctions.v41".to_owned()],
        hits: Vec::new(),
    });
    *around.person.lock().unwrap() = Some(Person {
        names: vec!["Anna Smith".to_owned()],
        birth_year: Some(1980),
    });
}

/// The held movement of the samples, a second case, and one that asked for information.
fn cases(world: &World, given: &str, at: &Moments<'_>) {
    let due = &at.0[1];
    let amount = match given {
        "the amount is above the release limit" => 9_000,
        _ => 1_000,
    };
    let kind = match given {
        "an assigned case of the kind aml" => "aml",
        "an amount is kept" => "customer_report",
        _ => "held_movement",
    };
    let subject = match kind {
        "customer_report" => REPORT,
        _ => MOVEMENT,
    };
    let claimed = [
        "the case is assigned",
        "the amount is above the release limit",
        "an assigned case of the kind aml",
        "the screening of the payment is unclear",
    ];
    let (state, assigned, revision) = if claimed.contains(&given) {
        ("assigned", format!("'{STAFF}'"), 2)
    } else {
        ("open", "NULL".to_owned(), 1)
    };
    let columns = "id, kind, subject, party, parties, state, assigned_to, revision, due_at,
        amount, release_limit";
    world.tamper(&format!(
        "INSERT INTO risk.case_file ({columns}) VALUES ('{}', '{kind}', '{subject}', '{PARTY}',
         ARRAY['{PARTY}'], '{state}', {assigned}, {revision}, '{due}', {amount}, 5000)",
        uuid(&case(1))
    ));
    world.tamper(&format!(
        "INSERT INTO risk.case_file (id, kind, subject, state, due_at)
         VALUES ('{}', 'fraud', '{PAYEE}', 'open', '{due}')",
        uuid(&case(2))
    ));
    world.tamper(&format!(
        "INSERT INTO risk.case_file (id, kind, subject, party, parties, state, due_at, paused_at)
         VALUES ('{}', 'fraud', '{PERSON}', '{PERSON}', ARRAY['{PERSON}'], 'waiting', '{due}',
         now())",
        uuid(&case(3))
    ));
    let state = match given {
        "the request is closed" => "closed",
        _ => "asked",
    };
    world.tamper(&format!(
        "INSERT INTO risk.information_request (id, case_id, party, movement, asked, answer_by,
         state, asked_by) VALUES ('{}', '{}', '{PERSON}', '{MOVEMENT}',
         ARRAY['source_of_money'], '{due}', '{state}', '{STAFF}')",
        sample(5),
        uuid(&case(3))
    ));
    if given == "the screening of the payment is unclear" {
        world.tamper(&format!(
            "INSERT INTO risk.screening (id, subject, cause, movement, state)
             VALUES (gen_random_uuid(), '{PAYEE}', 'payment', '{MOVEMENT}', 'unclear')"
        ));
    }
}

/// The stored decision of the samples, and the history that a trial reads.
fn decisions(world: &World) {
    let cases: Value = serde_json::from_str(risk::CASES).unwrap();
    let all = cases.as_array().unwrap();
    let read = all.iter().find(|c| c["operation"] == "GetDecision");
    let record = read.unwrap()["answer"]["record"].to_string();
    world.tamper(&format!(
        "INSERT INTO risk.decision (id, kind, subject, party, decision, reason_code, record)
         VALUES ('{}', 'payment', 'mov_read', '{PARTY}', 'hold', 'TAKEOVER', '{record}')",
        sample(1)
    ));
    let facts = r#"{"kind":"payment","type":"transfer","amount":20000}"#;
    world.tamper(&format!(
        "INSERT INTO risk.decision (id, kind, subject, decision, reason_code, record, facts, at)
         SELECT gen_random_uuid(), 'payment', 'mov_before_' || n, 'allow', 'NONE', '{{}}',
         CASE WHEN n = 0 THEN '{{}}' ELSE '{facts}' END,
         now() - CASE WHEN n = 0 THEN interval '31 days' ELSE n * interval '1 hour' END
         FROM generate_series(0, 40) AS n;
         INSERT INTO risk.result (decision_id, result) SELECT id, 'confirmed'
         FROM risk.decision WHERE subject IN ('mov_before_1', 'mov_before_2', 'mov_before_3')"
    ));
}

/// The list entry, the lists of the screening and the silent run.
fn lists(world: &World, given: &str, at: &Moments<'_>) {
    let [first, next] = at.0;
    let (list, state, confirmed) = match given {
        "another person has set a block entry" | "a block entry is active" => {
            ("block", "provisional", None)
        }
        "an allow entry is active" => ("allow", "active", Some(CO_SIGNER)),
        _ => ("block", "active", Some(CO_SIGNER)),
    };
    let owner = match given {
        "another person has set a block entry" => CO_SIGNER,
        _ => STAFF,
    };
    let confirmed = confirmed.map_or_else(|| "NULL".to_owned(), |c| format!("'{c}'"));
    let (exempts, most, currency) = match list {
        "allow" => ("ARRAY['large']", "1000", "'XAF'"),
        _ => ("'{}'", "NULL", "NULL"),
    };
    // An entry stands only where a sample asks about one: it would change other decisions.
    let asked = given.is_empty() || given.contains("entry");
    let insert = format!(
        "INSERT INTO risk.list_entry (id, list, subject_kind, subject, exempts, amount_max,
         currency, state, reason_code, owner, confirmed_by, confirm_by, starts_at, expires_at)
         VALUES ('{}', '{list}', 'party', '{PARTY}', {exempts}, {most}, {currency}, '{state}',
         'fraud', '{owner}', {confirmed}, '{next}', '{first}', '{next}')",
        sample(6)
    );
    if asked {
        world.tamper(&insert);
    }
}

/// The screening, the trial and the silent run.
fn screenings(world: &World, given: &str) {
    world.tamper(
        "INSERT INTO risk.list_state (list, version, published_at)
         VALUES ('sanctions', 'v41', now() - interval '1 hour')",
    );
    let version = version(given);
    if given != "no trial has run for the version" {
        world.tamper(&format!(
            "INSERT INTO risk.trial (content_hash, result) VALUES ('{}', '{{}}')",
            hash(&version.rules)
        ));
    }
    if given == "a silent run is running" {
        for end in [1, 2] {
            world.tamper(&format!(
                "INSERT INTO risk.silent_run
                 (version_id, content_hash, rules, mandatory, ready_at)
                 VALUES ('{}', 'running', '[]', '[]', now() + interval '2 days')",
                uuid(&format!("cfg_01m8qedc00e00800000000000{end}"))
            ));
        }
    }
    // A screening that waits holds payments, so it stands only where no payment is asked.
    if given.is_empty() {
        world.tamper(&format!(
            "INSERT INTO risk.screening (id, subject, cause, state)
             VALUES ('{}', '{PARTY}', 'payment', 'requested')",
            sample(3)
        ));
    }
}

/// The rating, the links of staff, the report of suspicion, amounts and protections.
fn others(world: &World, given: &str, at: &Moments<'_>) {
    let [first, next] = at.0;
    let rating = match given {
        "the rating is medium" => "medium",
        _ => "low",
    };
    let factors = r#"[{"factor":"country","class":"home","points":20,"weight":100}]"#;
    world.tamper(&format!(
        "INSERT INTO risk.rating (party, rating, state, points, factors, set_by, review_at)
         VALUES ('{PARTY}', '{rating}', 'current', 20, '{factors}', 'calculation', '2029-12-01')"
    ));
    let related = match given {
        "the case is about a relation of the assignee" => (OTHER_STAFF, PAYEE, PARTY),
        _ => (LINKED, PARTY, OTHER),
    };
    world.tamper(&format!(
        "INSERT INTO risk.staff_link (staff, own_party, related, first_staff, second_staff)
         VALUES ('{}', '{}', ARRAY['{}'], '{STAFF}', '{CO_SIGNER}')",
        related.0, related.1, related.2
    ));
    let (state, approved) = match given {
        "another person has prepared a report" => ("prepared", "NULL".to_owned()),
        _ => ("approved", format!("'{STAFF}'")),
    };
    world.tamper(&format!(
        "INSERT INTO risk.suspicion_report (id, case_id, parties, movements, grounds, note_ref,
         prepared_by, approved_by, state, due_at) VALUES ('{}', '{}', ARRAY['{PARTY}'],
         ARRAY['{MOVEMENT}'], ARRAY['splitting'], 'nte_01m8qedc00e008000000000001',
         '{CO_SIGNER}', {approved}, '{state}', '{next}')",
        sample(7),
        uuid(&case(1))
    ));
    if given.contains("kept")
        || given.contains("report of a first payment")
        || given.contains("shop")
    {
        world.tamper(&format!(
            "INSERT INTO risk.completed (movement, kind, source, destination, amount, currency,
             completed_at) VALUES ('{MOVEMENT}', 'transfer', '{PARTY}', '{PAYEE}', 5000, 'XAF',
             '{first}')"
        ));
    }
    if given == "an amount is kept" {
        world.tamper(&format!(
            "INSERT INTO risk.kept (movement, restriction, report, reporter, wallet, amount,
             currency, ends_at, state) VALUES ('{MOVEMENT}', '{}', '{REPORT}', '{PARTY}',
             'wal_01m8qedc00e008000000000001', 3000, 'XAF', now() + interval '1 hour', 'kept')",
            sample(2)
        ));
    }
    if given == "a stop is active" {
        world.tamper(&format!(
            "INSERT INTO risk.protection (party, stopped) VALUES ('{PARTY}', true)"
        ));
    }
}
