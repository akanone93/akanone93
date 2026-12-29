// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The rows and facts that the samples name, put into a database for the interface checks.

use kit_contract::testing::{COMPANY, PERSON};
use kit_ids::{MovementId, QuoteId};
use trust::QuoteFacts;

use crate::report::{inside, payment};
use crate::world::{OTHER, World, at, hex, party};

const THIRD: &str = "pty_01jv000000e00800000000000m";
pub(crate) const LEAVER: &str = "pty_01m8qedc00e008000000000002";
const TIME: &str = "2026-12-01T09:15:04.120Z";

pub(crate) fn of_party(text: &str) -> String {
    hex(&party(text).to_bytes())
}

/// The ID of a sample as the database reads it.
fn id(prefix: &str, number: u32) -> String {
    let text = format!("{prefix}_01m8qedc00e00800000000{number:04}");
    let bytes = match prefix {
        "rel" => kit_ids::RelationId::parse(&text).unwrap().to_bytes(),
        "frp" => kit_ids::FraudReportId::parse(&text).unwrap().to_bytes(),
        "mov" => MovementId::parse(&text).unwrap().to_bytes(),
        _ => kit_ids::WalletId::parse(&text).unwrap().to_bytes(),
    };
    hex(&bytes)
}

pub(crate) fn relation(number: u32, party: &str, trusted: &str, state: &str) -> String {
    let (id, party, trusted) = (id("rel", number), of_party(party), of_party(trusted));
    format!(
        "INSERT INTO trust.trusted_person (cause_id, relation_id, party_id, trusted_party_id,
             above_minor, currency, also, state, active_at, serves_most, ends_at)
         VALUES (gen_random_uuid(), '{id}', '{party}', '{trusted}', 100000, 'ETB', '{{}}',
             '{state}', CASE WHEN '{state}' <> 'invited' THEN now() END,
             CASE WHEN '{state}' <> 'invited' THEN 5 END,
             CASE WHEN '{state}' = 'leaving' THEN now() + interval '1 day' END);"
    )
}

pub(crate) fn report(number: u32, party: &str) -> String {
    let (id, owner) = (id("frp", number), of_party(party));
    let by = if party == COMPANY {
        "company"
    } else {
        "person"
    };
    format!(
        "INSERT INTO trust.fraud_report (cause_id, id, number, request, party_id, reported_by,
             entered_by, caller_proved, kind, created_at, decide_by)
         OVERRIDING SYSTEM VALUE
         VALUES (gen_random_uuid(), '{id}', 100{number}, 'sample {number}', '{owner}', '{owner}',
             '{by}', true, 'not_me', '{TIME}', timestamptz '{TIME}' + interval '2 h');"
    )
}

/// The report names a payment to a receiver of its own.
fn names(report: u32, party: &str, movement: u32) -> String {
    let (report, payer, movement) = (id("frp", report), of_party(party), id("mov", movement));
    let (receiver, wallet) = (of_party(THIRD), id("wal", 1));
    format!(
        "INSERT INTO trust.report_payment (cause_id, report_id, movement_id, party_id, payer_id,
             amount, currency, made_at, outside, receiver, payee_id, wallet_id)
         VALUES (gen_random_uuid(), '{report}', '{movement}', '{payer}', '{payer}', 100, 'ETB',
             '{TIME}', false, sha256('receiver'), '{receiver}', '{wallet}');"
    )
}

fn kept(report: u32, movement: u32) -> String {
    let (report, movement) = (id("frp", report), id("mov", movement));
    format!(
        "INSERT INTO trust.kept_amount (cause_id, movement_id, report_id, approval_id, content,
             request, session_id, keep_window, keep_time, per_reporter, receiver_id, wallet_id,
             state, amount, currency, restriction_id, ends_at, check_at)
         SELECT gen_random_uuid(), movement_id, report_id, gen_random_uuid(), 'c', 'r',
             gen_random_uuid(), 86400, 86400, 2, payee_id, wallet_id, 'kept', 100, 'ETB',
             gen_random_uuid(), now() + interval '1 day', now() + interval '1 day'
         FROM trust.report_payment
         WHERE report_id = '{report}' AND movement_id = '{movement}';"
    )
}

fn choice(party: &str, first: &str, pending: bool) -> String {
    let party = of_party(party);
    let waiting = if pending {
        format!(
            "INSERT INTO trust.proof_given (cause_id, party_id, kind, approval_id, content,
                 request, session_id)
             VALUES (gen_random_uuid(), '{party}', 'first_payment', gen_random_uuid(), 'c', 'r',
                 gen_random_uuid());
             UPDATE trust.choice SET pending_first = 'at_once', pending_wait = 0,
                 pending_from = now() + interval '1 day',
                 pending_proof = (SELECT max(id) FROM trust.proof_given)
                 WHERE party_id = '{party}';"
        )
    } else {
        String::new()
    };
    format!(
        "INSERT INTO trust.choice (cause_id, party_id, first_payment)
         VALUES (gen_random_uuid(), '{party}', '{first}');{waiting}"
    )
}

fn shown(party: &str, ago: &str) -> String {
    let party = of_party(party);
    let quote = QuoteId::parse("qte_01m8qedc00e008000000000001").unwrap();
    let quote = hex(&quote.to_bytes());
    format!(
        "INSERT INTO trust.warning_answer (cause_id, quote_id, warning, party_id, quote_until,
             shown_at, pause_seconds)
         VALUES (gen_random_uuid(), '{quote}', 'fake_police', '{party}', '2100-01-01',
             now() - interval '{ago}', 10);"
    )
}

/// Three shown, one of them stopped, for the report of the warnings.
fn effects_of_warnings() -> String {
    let party = of_party(PERSON);
    format!(
        "INSERT INTO trust.warning_answer (cause_id, quote_id, warning, party_id, quote_until,
             pause_seconds, answer, answered_at, language, text_version, channel, pass_hash,
             recorded_at)
         SELECT gen_random_uuid(), gen_random_uuid(), 'fake_police', '{party}', '2100-01-01', 10,
             CASE WHEN n = 1 THEN 'stopped' END, CASE WHEN n = 1 THEN now() END,
             CASE WHEN n = 1 THEN 'en' END, CASE WHEN n = 1 THEN 'v' END,
             CASE WHEN n = 1 THEN 'app' END, CASE WHEN n = 1 THEN sha256('pass') END,
             CASE WHEN n = 1 THEN now() END
         FROM generate_series(1, 3) AS n;"
    )
}

fn notice(number: u32) -> String {
    format!(
        "INSERT INTO trust.fraud_notice (cause_id, id, warnings, starts_at, until_at,
             published_by, second_by, most)
         VALUES (gen_random_uuid(), '00000000-0000-4000-8000-{number:012}', '{{}}', now(),
             now() + interval '1 day', gen_random_uuid(), gen_random_uuid(), 2);"
    )
}

/// The rows of the relations of a sample. `PERSON` is the caller: the person for whom the
/// trusted person stands in most operations, the trusted person in an answer and resignation.
fn relations(operation: &str, given: &str) -> String {
    let second = given == "a second request";
    let others = relation(2, OTHER, THIRD, "invited");
    let own = match operation {
        "RemoveTrustedPerson" if second => relation(1, PERSON, OTHER, "leaving"),
        "RemoveTrustedPerson" => relation(1, PERSON, OTHER, "active"),
        "AnswerInvitation" => relation(1, OTHER, PERSON, "invited"),
        "Resign" if second => relation(3, OTHER, PERSON, "active"),
        "Resign" => relation(1, OTHER, PERSON, "active"),
        _ => String::new(),
    };
    others + &own
}

/// The rows of the reports of a sample; `owner` is the party of the caller.
fn reports(operation: &str, given: &str, owner: &str) -> String {
    let mut rows = report(2, OTHER);
    let needs_own = matches!(
        operation,
        "AddToReport" | "WithdrawReport" | "GetReport" | "GetReportNote" | "ListReports"
    ) || matches!(given, "an open report" | "others report");
    if needs_own {
        rows += &report(1, owner);
        // The other report that the second request of a withdrawal names.
        if operation == "WithdrawReport" {
            rows += &report(3, owner);
        }
    }
    match given {
        "an open report" => rows += &names(1, owner, 1),
        "others report" => rows += &(names(1, owner, 1) + &names(2, OTHER, 5)),
        "an amount is kept" if operation == "WithdrawReport" => {
            rows += &(names(1, owner, 1) + &kept(1, 1));
        }
        _ => {}
    }
    rows
}

pub(crate) fn rows_of(operation: &str, given: &str, owner: &str) -> String {
    let code = format!(
        "INSERT INTO trust.stop_code (party_id, code_mac, cause_id)
         VALUES ('{}', sha256('code'), gen_random_uuid());",
        of_party(PERSON)
    );
    let more = match operation {
        "SetProtection" => match given {
            "a looser choice waits" => choice(owner, "off", true),
            "a second request" | "new payees are off" => choice(owner, "off", false),
            _ => String::new(),
        },
        "AnswerWarning" => match given {
            "too early" => shown(owner, "0 s"),
            "another quote" => String::new(),
            _ => shown(owner, "1 h"),
        },
        "GetWarningReport" => effects_of_warnings(),
        "PublishFraudNotice" if given == "the limit of notices is reached" => {
            notice(8) + &notice(9)
        }
        "EndFraudNotice" => notice(1) + &notice(2),
        // The staged reports have numbers below those that the module gives from here on.
        _ => {
            relations(operation, given)
                + &reports(operation, given, owner)
                + "ALTER TABLE trust.fraud_report ALTER COLUMN number RESTART WITH 5000;"
        }
    };
    code + &more
}

/// Puts rows past every guard into the database.
pub(crate) fn put(world: &World, statements: &str) {
    const TABLES: [&str; 9] = [
        "stop_code",
        "trusted_person",
        "fraud_report",
        "report_payment",
        "kept_amount",
        "proof_given",
        "choice",
        "warning_answer",
        "fraud_notice",
    ];
    let switch = |word: &str| {
        TABLES
            .map(|t| format!("ALTER TABLE trust.{t} {word} TRIGGER USER;"))
            .concat()
    };
    let _ = world.db.ask(&format!(
        "{}{statements}{}",
        switch("DISABLE"),
        switch("ENABLE")
    ));
}

/// What `movement` knows of the quotes and payments of the samples.
pub(crate) fn known(world: &World, owner: &str, given: &str) {
    let mut state = world.stub.state();
    let quotes = state.quotes.as_mut().unwrap();
    let warns = if given == "another quote" {
        "investment"
    } else {
        "fake_police"
    };
    for (number, whose) in [(1, owner), (2, OTHER)] {
        let quote = format!("qte_01m8qedc00e00800000000000{number}");
        let facts = QuoteFacts {
            party: party(whose),
            warnings: vec![warns.to_owned()],
            until: at("2100-01-01T00:00:00.000Z"),
        };
        quotes.insert(QuoteId::parse(&quote).unwrap(), facts);
    }
    let payments = state.reports.payments.as_mut().unwrap();
    let mut old = payment(owner, inside(THIRD));
    old.made_at = at("2020-01-01T00:00:00.000Z");
    let all = [
        (1, payment(owner, inside(THIRD))),
        (2, payment(OTHER, inside(THIRD))),
        (9, old),
    ];
    for (number, facts) in all {
        let movement = format!("mov_01m8qedc00e00800000000{number:04}");
        payments.insert(MovementId::parse(&movement).unwrap(), facts);
    }
}

/// What the module counts as done: a second effect would add to it.
pub(crate) fn counted(world: &World) -> usize {
    let count = world.ask(
        "SELECT (SELECT coalesce(sum(stop_no + lift_no), 0) FROM trust.protection)
            + (SELECT count(*) FROM trust.used_approval)
            + (SELECT count(*) FROM trust.put_off)
            + (SELECT count(*) FROM trust.stop_code WHERE code_mac IS NULL)
            + (SELECT count(*) FROM trust.request WHERE answer IS NOT NULL)
            + (SELECT count(*) FROM trust.kit_outbox)
            + (SELECT count(*) FROM trust.fraud_report)
            + (SELECT count(*) FROM trust.fraud_report WHERE state <> 'open')
            + (SELECT count(*) FROM trust.report_fact)
            + (SELECT count(*) FROM trust.fraud_notice)
            + (SELECT count(*) FROM trust.fraud_notice WHERE state = 'over')
            + (SELECT count(*) FROM trust.trusted_person WHERE state = 'ended')
            + (SELECT count(*) FROM trust.warning_answer WHERE answer IS NOT NULL)",
    );
    count.parse().unwrap()
}
