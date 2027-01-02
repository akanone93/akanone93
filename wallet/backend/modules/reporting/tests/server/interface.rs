// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The real module passes the suite of its interface. A situation of the samples is written
//! by the owner of the database with the IDs and times of the samples.

use aws_lc_rs::aead::{AES_256_GCM, Aad, RandomizedNonceKey};
use kit_contract::suite::Bench;
use kit_contract::{Body, Call, Door, Halted, Operation, enter, leave};
use kit_ids::Instant;
use reporting::{CheckRule, Definition, OPERATIONS, ReportApi, RuleTest, delivered, op};
use std::fmt::Write as _;

use crate::world::{CHECKER, DAY_MILLIS, NOW, Stop, World, change, read};

const RUN: [&str; 2] = [
    "rpt_01m8qedc00e008000000000001",
    "rpt_01m8qedc00e008000000000002",
];
const SUBMISSION: [&str; 2] = [
    "00000000-0000-4000-8000-000000000001",
    "00000000-0000-4000-8000-000000000002",
];
/// The member of staff of the suite.
const ASKER: &str = "stf_01jv000000e00800000000000b";

/// The UUID of an ID as the database writes it.
fn uuid(id: &str) -> String {
    const DIGITS: &str = "0123456789abcdefghjkmnpqrstvwxyz";
    let (_, text) = id.split_once('_').unwrap();
    let number = text.chars().fold(0_u128, |all, digit| {
        (all << 5) | u128::try_from(DIGITS.find(digit).unwrap()).unwrap()
    });
    let hex = format!("{number:032x}");
    format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}

fn by_the_owner(world: &World, statements: &[String]) {
    let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'report.RequestReport', \
                 '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
    let mut all = vec!["BEGIN", cause];
    all.extend(statements.iter().map(String::as_str));
    all.push("COMMIT");
    world.db.psql("postgres", &all).unwrap();
}

fn at(millis: i64) -> String {
    format!("timestamptz 'epoch' + {millis} * interval '1 millisecond'")
}

/// A run, queued or ready with the file of the samples.
fn run(place: usize, ready: bool, expires: i64) -> Vec<String> {
    let id = uuid(RUN[place]);
    let spec = r#"{"definition_code":"system_health","version":1,"data_set":"system",
        "period_from":"2026-11-30","period_to":"2026-11-30","format":"csv",
        "columns":["category"],"grouping":["category"],"category":null,"party_id":null,
        "class":"open","kind":"management","area":"operations","personal":false,
        "checks":["sum_matches"],"xml":null}"#;
    let mut statements = vec![format!(
        "INSERT INTO report.run (id, definition_code, definition_version, period_from,
             period_to, request_digest, state, spec, requested_by, requested_at)
         VALUES ('{id}', 'system_health', 1, '2026-11-30', '2026-11-30', sha256('{place}'),
             'queued', '{spec}', '{ASKER}', {})",
        at(NOW)
    )];
    if ready {
        statements.push(format!(
            "UPDATE report.run SET state = 'running' WHERE id = '{id}'"
        ));
        statements.push(format!(
            "INSERT INTO report.run_line (run_id, n, line_key, category, records)
             VALUES ('{id}', 1, 'a', 'cash', 1)"
        ));
        statements.push(format!(
            "UPDATE report.run SET state = 'ready', sha256 = decode('5be08c9684a1d25efcee09318204824278b08bbfb4aef973ffefd0b9d7478313', 'hex'),
                 line_count = 2, size_bytes = 4, parts = 1, file_ref = '{id}/1',
                 data_as_of = {}, expires_at = {} WHERE id = '{id}'",
            at(NOW),
            at(expires)
        ));
    }
    statements
}

fn obligation(place: usize) -> String {
    format!(
        "INSERT INTO report.submission (id, obligation_code, due_at, state, definition_code)
         VALUES ('{}', 'wallet_returns', {}, 'open', 'system_health')",
        SUBMISSION[place],
        at(1_799_971_200_000 + i64::try_from(place).unwrap())
    )
}

fn attach(place: usize, approved: bool) -> Vec<String> {
    let id = SUBMISSION[place];
    let mut statements = vec![
        obligation(place),
        format!(
            "UPDATE report.submission SET state = 'prepared', report_id = '{}',
                 sha256 = decode('5be08c9684a1d25efcee09318204824278b08bbfb4aef973ffefd0b9d7478313', 'hex'), preparer = '{CHECKER}',
                 attempt = 1 WHERE id = '{id}'",
            uuid(RUN[0])
        ),
    ];
    if approved {
        statements.push(format!(
            "UPDATE report.submission SET state = 'approved',
                 approver = 'stf_01jv000000e00800000000000m' WHERE id = '{id}'"
        ));
    }
    statements
}

fn hex_sum(bytes: &[u8]) -> String {
    let sum = aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256, bytes);
    sum.as_ref().iter().fold(String::new(), |mut out, byte| {
        write!(out, "{byte:02x}").unwrap();
        out
    })
}

/// Stores the sealed file of the samples, `a,b` and a line end.
fn file(world: &World, place: usize) -> String {
    let name = format!("{}/1", uuid(RUN[place]));
    let key = RandomizedNonceKey::new(&AES_256_GCM, &[5; 32]).unwrap();
    let mut text = b"a,b\n".to_vec();
    let bound = format!("{name}#0").into_bytes();
    let nonce = key
        .seal_in_place_append_tag(Aad::from(bound), &mut text)
        .unwrap();
    let mut sealed = nonce.as_ref().to_vec();
    sealed.append(&mut text);
    let sum = hex_sum(&sealed);
    let reference = format!("{place:032x}");
    let owner = uuid(RUN[place]);
    let key = (reference.clone(), owner.clone());
    world.fakes.files.lock().unwrap().insert(key, sealed);
    format!(
        "INSERT INTO report.part (run_id, attempt, position, reference, sha256, stored_at) \
         VALUES ('{owner}', 1, 0, '{reference}', '\\x{sum}', {NOW})"
    )
}

/// The definitions of the samples: an `open` one, a financial one and a broken one.
fn definitions(world: &World) {
    world.settings(|s| {
        let find = |code: &str| delivered().into_iter().find(|d| d.code == code).unwrap();
        let health = find("system_health");
        let broken = Definition {
            code: "broken".to_owned(),
            columns: vec!["no_such_field".to_owned()],
            ..health.clone()
        };
        s.definitions = vec![health, find("trial_balance"), broken];
        s.rules = vec![CheckRule {
            code: "sum_matches".to_owned(),
            test: RuleTest::NotEmpty,
        }];
    });
}

async fn situation(given: &str) -> World {
    let world = World::new().await;
    definitions(&world);
    let later = NOW + 30 * DAY_MILLIS;
    let mut statements = Vec::new();
    match given {
        "filled days" => {
            let mut context = world.context();
            let now = Instant::from_unix_millis(NOW).unwrap();
            world
                .module
                .covered(&mut context, "system", now)
                .await
                .unwrap();
        }
        "a covered day is closing" => {
            let mut open = world.fakes.open_days.lock().unwrap();
            open.push("2026-11-30".to_owned());
        }
        "approved suspicions" => {
            let mut cases = world.fakes.suspicions.lock().unwrap();
            cases.push("cas_01m8qedc00e008000000000001".to_owned());
            cases.push("cas_01m8qedc00e008000000000002".to_owned());
        }
        "two deliveries" => {
            for day in ["2026-11-29", "2026-11-30"] {
                statements.push(format!(
                    "INSERT INTO report.gl_delivery (business_date, state, source_sum,
                         mapping_version, control_sum, file, line_count)
                     VALUES ('{day}', 'queued', sha256('s'), 1, sha256('a,b'), 'a,b', 0)"
                ));
                statements.push(format!(
                    "UPDATE report.gl_delivery SET state = 'delivered', receipt_ref = 'RC1'
                     WHERE business_date = '{day}'"
                ));
            }
        }
        "a code has no mapping" => statements.push(
            "INSERT INTO report.gl_delivery (business_date, state, source_sum)
             VALUES ('2026-11-30', 'blocked', sha256('s'))"
                .to_owned(),
        ),
        "a queued run" => statements = run(0, false, later),
        "two queued runs" => statements = [run(0, false, later), run(1, false, later)].concat(),
        "a ready run" => statements = run(0, true, later),
        "two files" => {
            statements = [run(0, true, later), run(1, true, later)].concat();
            statements.push(file(&world, 0));
            statements.push(file(&world, 1));
        }
        "the file has expired" => statements = run(0, true, NOW - 1),
        "an obligation" => statements = vec![obligation(0)],
        "a prepared return" | "a prepared submission" => {
            statements = [run(0, true, later), attach(0, false)].concat();
        }
        "two ready runs" => {
            statements = [run(0, true, later), run(1, true, later)].concat();
            statements.extend([obligation(0), obligation(1)]);
        }
        "two prepared returns" => {
            statements = [run(0, true, later), attach(0, false), attach(1, false)].concat();
        }
        "a check rule has failed" => {
            statements = [run(0, true, later), attach(0, false)].concat();
            world.settings(|s| s.rules[0].test = RuleTest::NoCategory("cash".to_owned()));
        }
        "two approved returns" => {
            statements = [run(0, true, later), attach(0, true), attach(1, true)].concat();
            statements.push(file(&world, 0));
            statements.push(format!(
                "INSERT INTO report.download (run_id, staff_id, key, position, at, reason)
                 VALUES ('{}', '{CHECKER}', gen_random_uuid(), 0, now(), '\\x00')",
                uuid(RUN[0])
            ));
        }
        _ => {}
    }
    if !statements.is_empty() {
        by_the_owner(&world, &statements);
    }
    world
}

/// The module in one situation, with what the situation itself wrote.
struct Real(World, u64);

fn written(world: &World) -> u64 {
    world.count(
        "SELECT (SELECT coalesce(sum(revision), 0) FROM report.run)
             + (SELECT count(*) FROM report.run)
             + (SELECT coalesce(sum(revision), 0) FROM report.submission)
             + (SELECT count(*) FROM report.download)
             + (SELECT count(*) FROM report.sar)
             + (SELECT coalesce(sum(revision), 0) FROM report.gl_delivery)",
    )
}

macro_rules! writes {
    ($door:expr, $call:expr, $request:expr, $op:ident, $method:ident) => {{
        let (admitted, request) = enter::<op::$op>($call, $request)?;
        let answer = change!($door.0, $method, admitted, request).map_err(halted)?;
        Ok(leave(&answer))
    }};
}

macro_rules! reads {
    ($door:expr, $call:expr, $request:expr, $op:ident, $method:ident) => {{
        let (admitted, request) = enter::<op::$op>($call, $request)?;
        let answer = read!($door.0, $method, admitted, request).map_err(halted)?;
        Ok(leave(&answer))
    }};
}

fn halted(stop: Stop) -> Halted {
    match stop {
        Stop::Refused(refusal) => refusal.pass().into(),
        Stop::Database(error) => panic!("{error}"),
    }
}

impl Door for Real {
    fn operations(&self) -> &'static [Operation] {
        OPERATIONS
    }

    async fn call(&self, call: &Call, operation: &str, request: Body) -> Result<Body, Halted> {
        match operation {
            "ListReports" => reads!(self, call, request, ListReports, list_reports),
            "RequestReport" => writes!(self, call, request, RequestReport, request_report),
            "CancelReport" => writes!(self, call, request, CancelReport, cancel_report),
            "GetReport" => reads!(self, call, request, GetReport, get_report),
            "DownloadReport" => {
                let (admitted, request) = enter::<op::DownloadReport>(call, request)?;
                let mut context = self.0.context();
                let answer = self
                    .0
                    .module
                    .download_report(&mut context, &admitted, request);
                Ok(leave(&answer.await.map_err(kit_contract::Halt::pass)?))
            }
            "ListObligations" => reads!(self, call, request, ListObligations, list_obligations),
            "GetSubmission" => reads!(self, call, request, GetSubmission, get_submission),
            "PrepareSubmission" => {
                writes!(self, call, request, PrepareSubmission, prepare_submission)
            }
            "ApproveSubmission" => {
                writes!(self, call, request, ApproveSubmission, approve_submission)
            }
            "SubmitReport" => {
                let (admitted, request) = enter::<op::SubmitReport>(call, request)?;
                let mut context = self.0.context();
                let answer = self
                    .0
                    .module
                    .submit_report(&mut context, &admitted, request);
                Ok(leave(&answer.await.map_err(kit_contract::Halt::pass)?))
            }
            "PrepareSuspiciousReport" => writes!(
                self,
                call,
                request,
                PrepareSuspiciousReport,
                prepare_suspicious_report
            ),
            "RepeatDelivery" => writes!(self, call, request, RepeatDelivery, repeat_delivery),
            "ListDeliveries" => reads!(self, call, request, ListDeliveries, list_deliveries),
            "GetFigures" => reads!(self, call, request, GetFigures, get_figures),
            other => panic!("no operation {other}"),
        }
    }
}

struct Database;

impl Bench for Database {
    type Door = Real;

    fn stage(&self, given: &str) -> impl Future<Output = Real> + Send {
        let given = given.to_owned();
        let handle = tokio::runtime::Handle::current();
        // The changes of a situation cannot move between threads: it is made on one.
        let world = std::thread::spawn(move || handle.block_on(situation(&given)));
        let world = world.join().unwrap();
        let before = written(&world);
        core::future::ready(Real(world, before))
    }

    fn effects(&self, door: &Real) -> impl Future<Output = usize> + Send {
        let count = written(&door.0) - door.1;
        core::future::ready(usize::try_from(count).unwrap())
    }
}
#[tokio::test(flavor = "multi_thread")]
async fn the_real_module_passes_the_suite() {
    let found = Box::pin(reporting::suite::run(&Database)).await;
    assert!(found.is_empty(), "{found:#?}");
}
