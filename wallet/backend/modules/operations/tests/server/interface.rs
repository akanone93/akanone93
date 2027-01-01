// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module passes the checks of its interface on a real database. A situation is made
//! when the first operation of it is asked, since one ID of the samples stands for items in
//! different states.

use core::fmt::Write as _;
use core::future::ready;

use kit_contract::suite::Bench;
use kit_contract::testing::{OTHER_STAFF, STAFF};
use kit_contract::{Body, Call, Declared, Door, Halted, Operation, enter, leave};
use kit_db::{Cause, DbError};
use kit_ids::Instant;
use operations::{OPERATIONS, OpsApi, Root, op};
use tokio::sync::OnceCell;

use crate::world::{HOUSE, WALLET, World, over};
use kit_money::Currency;
use operations::AdjustmentLine;

const PARTY: &str = "pty_01m8qedc00e008000000000001";
const FIRST: &str = "00000000-0000-4000-8000-000000000001";
const CHANGE: &str = "chg_01m8qedc00e008000000000001";
const SUBJECT: &str = "mov_01m8qedc00e008000000000001";

/// Writes rows as the owner of the database, inside one cause.
pub(crate) fn seed(world: &World, statements: &[String]) {
    let cause = "SELECT kit.open_cause('bench', sha256('a'), 'ops.Seed', \
                 '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
    let mut all = vec!["BEGIN", cause];
    all.extend(statements.iter().map(String::as_str));
    all.push("COMMIT");
    world.db.psql("postgres", &all).unwrap();
}

fn view(age_seconds: u32) -> String {
    format!(
        "INSERT INTO operations.view (id, person_id, party_id, role_code, reason, subject_id,
            opened_at, expires_at, shown, restriction)
         VALUES ('{FIRST}', '{STAFF}', '{PARTY}', 'sample', 'call', '',
            now() - interval '{age_seconds} seconds',
            now() - interval '{age_seconds} seconds' + interval '900 seconds', 'all', '')"
    )
}

/// An item, and the way to the state it is to be in.
fn item(id: &str, state: &str, holder: &str) -> Vec<String> {
    let mut all = vec![format!(
        "INSERT INTO operations.item (id, kind, subject_id, party_id, priority, reason_code,
            deadline_at) VALUES ('{id}', 'held_movements', '{SUBJECT}', '{PARTY}', 0,
            'sample', '2099-12-01T09:15:04.120Z')"
    )];
    if state != "new" {
        all.push(format!(
            "UPDATE operations.item SET state = 'claimed', claimed_by = '{holder}',
                claimed_at = now(), last_activity_at = now() WHERE id = '{id}'"
        ));
    }
    if state == "proposed" {
        all.push(format!(
            "UPDATE operations.item SET state = 'proposed', proposal = 'release', proposed_by = '{holder}',
                change_id = '{CHANGE}' WHERE id = '{id}'"
        ));
    }
    all
}

/// What the operations on exports and bulk actions find.
fn exports_and_bulk(
    others: &std::sync::Arc<crate::world::Others>,
    operation: &str,
    given: &str,
    rows: &mut Vec<String>,
) {
    if operation.contains("Export") && operation != "RequestExport" {
        let owner = if given == "export_not_available" {
            OTHER_STAFF
        } else {
            STAFF
        };
        let id = kit_db::RowId::new(0x0000_0000_0000_4000_8000_0000_0000_0001_u128.to_be_bytes());
        let sealed = hex(&operations::Daily::seal(
            &**others,
            id.as_bytes(),
            b"sample",
        ));
        let digest = hex(&crate::world::mark(b"sample"));
        rows.push(format!(
            "INSERT INTO operations.export (id, owner, kind, row_count, sealed, digest, size,
                expires_at) VALUES ('{FIRST}', '{owner}', 'sample', 1, '\\x{sealed}',
                '\\x{digest}', 6, now() + interval '1 day')"
        ));
    }
    if operation.ends_with("Bulk") && operation != "PrepareBulk" {
        let mark = hex(&crate::world::mark(crate::parts::BULK_FILE));
        rows.push(format!(
            "INSERT INTO operations.bulk (id, preparer, action, class, file_hash, row_count,
                change_id) VALUES ('{FIRST}', 'stf_01m8qedc00e008000000000009',
                'identity.UnblockAccess', 2, '\\x{mark}', 1, '{CHANGE}')"
        ));
        rows.push(format!(
            "INSERT INTO operations.bulk_row (bulk_id, line, subject_id, party_id)
             VALUES ('{FIRST}', 1, '{PARTY}', '{PARTY}')"
        ));
    }
    if operation == "PrepareBulk" {
        *others.role.lock().unwrap() = Some("support_agent");
    } else if operation == "ApproveBulk" {
        *others.role.lock().unwrap() = Some("support_lead");
    }
}

fn situation(world: &World, operation: &str, given: &str) {
    let others = &world.others;
    *others.role.lock().unwrap() = Some(match operation {
        "ApproveAction" | "RejectAction" => "support_lead",
        "PrepareAction" => "support_agent",
        _ => "sample",
    });
    if given != "item_claimed" {
        let preparer = (OTHER_STAFF, "support_agent");
        others.roles.lock().unwrap().push(preparer);
    }
    *others.found.lock().unwrap() = 1;
    let mut rows = Vec::new();
    match given {
        // Only the owner of the table can make a view that began an hour ago.
        "view_expired" => rows.extend([
            "ALTER TABLE operations.view DISABLE TRIGGER guard_view".to_owned(),
            view(3600),
            "ALTER TABLE operations.view ENABLE TRIGGER guard_view".to_owned(),
        ]),
        "view_reason_invalid" => {}
        _ => rows.push(view(0)),
    }
    match (operation, given) {
        (_, "view_reason_invalid") => {}
        (_, "item_claimed") => rows.extend(item("sample", "claimed", OTHER_STAFF)),
        ("OpenCustomer", _) => rows.extend(item("sample", "claimed", STAFF)),
        ("ReleaseItem" | "HandOverItem" | "EscalateItem" | "CommentItem" | "DecideItem", _) => {
            rows.extend(item("sample", "claimed", STAFF));
        }
        ("LinkItems", _) => {
            rows.extend(item("sample", "claimed", STAFF));
            rows.extend(item("sample2", "new", ""));
        }
        ("ApproveDecision" | "ReturnItem", _) => {
            rows.extend(item("sample", "proposed", OTHER_STAFF));
        }
        ("TakeNext", _) => {
            rows.extend(item("sample", "new", ""));
            rows.extend(item("sample2", "new", ""));
        }
        _ => rows.extend(item("sample", "new", "")),
    }
    match given {
        "search_limit" => rows.push(format!(
            "INSERT INTO operations.search (id, person_id, kind, daily_max, at)
             SELECT gen_random_uuid(), '{STAFF}', 'phone', 20, now() FROM generate_series(1, 20)"
        )),
        "own_or_related_record" => rows.push(format!(
            "INSERT INTO operations.staff_link (id, person_id, party_id, kind, unit, from_at)
             VALUES (gen_random_uuid(), '{STAFF}', '{PARTY}', 'own', 'north', now())"
        )),
        "protected_record" => *others.protected.lock().unwrap() = true,
        "proposal_stale" => "changed".clone_into(&mut others.state.lock().unwrap()),
        "own_decision" => rows.push(format!(
            "INSERT INTO operations.decided (person_id, subject_id)
             VALUES ('{STAFF}', '{SUBJECT}')"
        )),
        _ => {}
    }
    if operation.ends_with("Adjustment")
        || operation.ends_with("Adjustments")
        || operation == "EnterAmount"
    {
        adjustment(&mut rows, operation, given);
    }
    if operation.contains("ShiftNote") || operation == "GetDay" {
        *others.unit.lock().unwrap() = Some("sample");
    }
    if operation == "AcknowledgeShiftNote" {
        rows.push(format!(
            "INSERT INTO operations.shift_note (id, team, shift, note, author) VALUES ('{FIRST}',
                'sample', 'sample', 'nte_01m8qedc00e008000000000001',
                'stf_01m8qedc00e008000000000009')"
        ));
    }
    exports_and_bulk(others, operation, given, &mut rows);
    match given {
        "customer_not_present" => *others.absent.lock().unwrap() = true,
        "note_has_customer_data" => *others.personal.lock().unwrap() = true,
        "adjustment_invalid" => *others.no_case.lock().unwrap() = true,
        "adjustment_funds" => *others.balance.lock().unwrap() = Some(100),
        "use_other_correction" => *others.refundable.lock().unwrap() = true,
        _ => {}
    }
    if matches!(operation, "ApproveAction" | "RejectAction") {
        let mark = hex(&crate::world::mark(b""));
        rows.push(format!(
            "INSERT INTO operations.action (id, action, subject_id, party_id, view_id, class,
                preparer, key, reason, change_id, subject_mark, content_mark)
             VALUES ('{FIRST}', 'identity.UnblockAccess', '{PARTY}', '{PARTY}', '{FIRST}', 2,
                '{OTHER_STAFF}', '{FIRST}', 'sample', '{CHANGE}', '\\x{mark}', '\\x00')"
        ));
    }
    seed(world, &rows);
    if operation == "VerifyAudit" {
        witness(world);
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut all, byte| {
        write!(all, "{byte:02x}").unwrap();
        all
    })
}

/// A prepared adjustment of 500 and, but for one situation, the own entries of those who
/// sign.
fn adjustment(rows: &mut Vec<String>, operation: &str, given: &str) {
    let preparer = if operation == "WithdrawAdjustment" {
        STAFF
    } else {
        "stf_01m8qedc00e008000000000009"
    };
    if operation == "PrepareAdjustment" {
        return;
    }
    let lines = [(HOUSE, true), (WALLET, false)].map(|(account, debit)| AdjustmentLine {
        account: account.to_owned(),
        debit,
        amount: 500,
    });
    // Above the limit, so that a second person still has something to sign.
    let limit = if operation == "ApproveAdjustment" {
        100
    } else {
        1000
    };
    let currency = Currency::parse("XAF").unwrap();
    let written = operations::journal(FIRST, currency, "compensation", "sample", &lines);
    let mark = hex(&crate::world::mark(&written));
    rows.push(format!(
        "INSERT INTO operations.adjustment (id, preparer, reason_code, case_id, evidence,
            currency, amount, limit_amount, step_amount, class, accounts, debits, amounts,
            before, after, parties, change_id, preview_hash, expires_at, high, created_at)
         VALUES ('{FIRST}', '{preparer}', 'compensation', 'sample', '{{{SUBJECT}}}', 'XAF', 500,
            {limit}, 100000, 2, '{{{HOUSE},{WALLET}}}', '{{t,f}}', '{{500,500}}',
            '{{10000,10000}}', '{{9500,10500}}', '{{{PARTY}}}', '{CHANGE}', '\\x{mark}',
            now() + interval '1 day', false, now())"
    ));
    if given == "amount_not_confirmed" || operation == "EnterAmount" {
        return;
    }
    for person in [STAFF, OTHER_STAFF] {
        rows.push(format!(
            "INSERT INTO operations.amount_entry (id, adjustment_id, person_id, currency,
                amount, tries_max, equal)
             VALUES (gen_random_uuid(), '{FIRST}', '{person}', 'XAF', 500, 2, false)"
        ));
    }
}

/// One entry, and the root of its minute as the watch would hold it.
fn witness(world: &World) {
    seed(
        world,
        &[format!(
            "INSERT INTO operations.audit (id, actor_kind, actor_id, channel, action,
                subject_ids, party_id, result, restriction) VALUES
             ('aud_01m8qedc00e008000000000001', 'staff', '{STAFF}', 'portal', 'ops.Seed',
                '{{}}', '', 'ok', '')"
        )],
    );
    let row = world.db.ask(
        "SELECT encode(hash, 'hex') || ' ' || (extract(epoch FROM at) * 1000)::bigint
         FROM operations.audit WHERE seq = 1",
    );
    let (hex, millis) = row.trim().split_once(' ').unwrap();
    let mut hash = [0_u8; 32];
    for (place, byte) in hash.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[2 * place..2 * place + 2], 16).unwrap();
    }
    let millis: u64 = millis.parse().unwrap();
    let minute = Instant::from_unix_millis(i64::try_from(millis - millis % 60_000).unwrap());
    let root = Root {
        seq: 1,
        minute: minute.unwrap(),
        hash,
    };
    *world.others.roots.lock().unwrap() = Some(vec![root]);
}

/// What a second effect of a repeat would add to. Two kinds of record are not one:
/// data is shown again when a read is repeated, so each showing is recorded (`OPS-016`,
/// `OPS-070`) and counts here once; and an owner applies one key once, however often it
/// is asked under it (`OPS-035`).
fn effects(world: &World) -> usize {
    let stored = world.db.ask(
        "SELECT count(*) FILTER (WHERE action NOT IN ('ops.SearchCustomers',
                'ops.GetCustomerSection', 'ops.RevealValue', 'ops.DownloadExport'))
            + count(DISTINCT (actor_id, action, subject_ids, result)) FILTER (WHERE action IN
                ('ops.SearchCustomers', 'ops.GetCustomerSection', 'ops.RevealValue', 'ops.DownloadExport'))
         FROM operations.audit",
    );
    let asked: std::collections::BTreeSet<String> =
        world.others.asked.lock().unwrap().iter().cloned().collect();
    stored.trim().parse::<usize>().unwrap() + asked.len()
}

struct Real {
    world: World,
    given: String,
    before: OnceCell<usize>,
}

enum Stop {
    Halted(Halted),
    Database(DbError),
}

impl From<DbError> for Stop {
    fn from(error: DbError) -> Self {
        Self::Database(error)
    }
}

macro_rules! writes {
    ($door:expr, $call:expr, $request:expr, $op:ident, $method:ident) => {{
        let (admitted, request) = enter::<op::$op>($call, $request)?;
        let name = <op::$op as Declared>::OPERATION.full_name;
        let module = &$door.world.module;
        let mut context = $door.world.context();
        let answer = context
            .transaction_boxed(Cause::operation(name), |tx| {
                let (admitted, request) = (&admitted, request.clone());
                Box::pin(async move {
                    let answer = OpsApi::$method(module, tx, admitted, request).await;
                    answer.map_err(|refusal| Stop::Halted(refusal.pass().into()))
                })
            })
            .await
            .map_err(|stop| match stop {
                Stop::Halted(halted) => halted,
                Stop::Database(error) => panic!("{error:?}"),
            })?;
        Ok(leave(&answer))
    }};
}

macro_rules! reads {
    ($door:expr, $call:expr, $request:expr, $op:ident, $method:ident) => {{
        let (admitted, request) = enter::<op::$op>($call, $request)?;
        let mut context = $door.world.context();
        let answer = OpsApi::$method(&$door.world.module, &mut context, &admitted, request)
            .await
            .map_err(|refusal| Halted::from(refusal.pass()))?;
        Ok(leave(&answer))
    }};
}

macro_rules! acts {
    ($door:expr, $call:expr, $request:expr, $op:ident, $method:ident) => {{
        let (admitted, request) = enter::<op::$op>($call, $request)?;
        let mut context = $door.world.context();
        let answer = OpsApi::$method(&$door.world.module, &mut context, &admitted, request)
            .await
            .map_err(|halt| Halted::from(halt.pass()))?;
        Ok(leave(&answer))
    }};
}

/// The call, for an adjustment with the two signatures over the journal that it keeps.
fn signed(door: &Real, call: &Call, operation: &str) -> Call {
    if operation != "ApproveAdjustment" {
        return call.clone();
    }
    // The suite signs for the only adjustment that it has put there.
    let principal = over(call.principal().clone(), door.world.kept_digest(FIRST));
    let features = OPERATIONS.iter().map(|operation| operation.feature);
    let signed = Call::new(principal, call.deadline())
        .with_features(features.filter(|feature| call.has_feature(feature)));
    match call.key() {
        Some(key) => signed.with_key(key.clone()),
        None => signed,
    }
}

macro_rules! door {
    ($($effect:ident $op:ident $method:ident;)+) => {
        async fn ask(
            door: &Real,
            call: &Call,
            operation: &str,
            request: Body,
        ) -> Result<Body, Halted> {
            let signed = Box::new(signed(door, call, operation));
            let call = &*signed;
            match operation {
                $(stringify!($op) => $effect!(door, call, request, $op, $method),)+
                other => panic!("no operation {other}"),
            }
        }
    };
}

door! {
    acts SearchCustomers search_customers;
    acts OpenCustomer open_customer;
    writes CloseCustomer close_customer;
    acts GetCustomerSection get_customer_section;
    acts RevealValue reveal_value;
    writes ConfirmPresence confirm_presence;
    reads ListViews list_views;
    acts PrepareAction prepare_action;
    acts RejectAction reject_action;
    acts ApproveAction approve_action;
    reads ListQueue list_queue;
    reads GetItem get_item;
    reads GetQueueStats get_queue_stats;
    acts ClaimItem claim_item;
    acts TakeNext take_next;
    writes ReleaseItem release_item;
    writes HandOverItem hand_over_item;
    writes EscalateItem escalate_item;
    writes CommentItem comment_item;
    writes LinkItems link_items;
    acts DecideItem decide_item;
    acts ApproveDecision approve_decision;
    writes ReturnItem return_item;
    reads ListAdjustments list_adjustments;
    reads GetAdjustment get_adjustment;
    acts PrepareAdjustment prepare_adjustment;
    writes WithdrawAdjustment withdraw_adjustment;
    writes EnterAmount enter_amount;
    acts ApproveAdjustment approve_adjustment;
    writes RejectAdjustment reject_adjustment;
    reads ListAudit list_audit;
    reads VerifyAudit verify_audit;
    reads ListExports list_exports;
    reads GetExport get_export;
    acts RequestExport request_export;
    writes DownloadExport download_export;
    reads ListBulk list_bulk;
    reads GetBulk get_bulk;
    acts PrepareBulk prepare_bulk;
    acts ApproveBulk approve_bulk;
    reads GetSystemState get_system_state;
    acts RepeatJob repeat_job;
    acts StopJob stop_job;
    writes SignChecklist sign_checklist;
    writes WriteShiftNote write_shift_note;
    writes AcknowledgeShiftNote acknowledge_shift_note;
    writes PublishAnnouncement publish_announcement;
    writes DeclareStaffLink declare_staff_link;
    reads GetDay get_day;
    reads ListFilters list_filters;
    writes PutFilter put_filter;
    writes EndFilter end_filter;
}

impl Door for Real {
    fn operations(&self) -> &'static [Operation] {
        OPERATIONS
    }

    async fn call(&self, call: &Call, operation: &str, request: Body) -> Result<Body, Halted> {
        // The stage is set without a stop.
        let nth = self.world.stop.disarm();
        self.before
            .get_or_init(|| async {
                situation(&self.world, operation, &self.given);
                effects(&self.world)
            })
            .await;
        self.world.stop.arm(nth);
        ask(self, call, operation, request).await
    }
}

struct Database;

impl Bench for Database {
    type Door = Real;

    fn stage(&self, given: &str) -> impl Future<Output = Real> + Send {
        let given = given.to_owned();
        async move {
            Real {
                world: World::new().await,
                given,
                before: OnceCell::new(),
            }
        }
    }

    fn effects(&self, door: &Real) -> impl Future<Output = usize> + Send {
        ready(effects(&door.world) - door.before.get().copied().unwrap_or(0))
    }
}

/// Cases of a saved filter that the samples take as there already: `action.rs` tries them.
const SEEDED: &[&str] = &[
    "ListFilters answers: ",
    "EndFilter answers: ",
    "EndFilter, a second request: ",
    "ops.ListFilters: ",
    "ops.EndFilter: ",
];

/// Cases that need a right of another module, which the declaration cannot name and the person
/// of the checks does not hold: `export.rs` tries them with and without it.
const OTHER_RIGHT: &[&str] = &[
    "an export with personal columns: ",
    "personal columns with one signature: ",
];

// Verifies: OPS-001, OPS-035.
#[tokio::test(flavor = "multi_thread")]
async fn the_module_passes_the_checks_of_its_interface() {
    let mut findings = Box::pin(operations::suite::run(&Database)).await;
    findings.retain(|finding| !SEEDED.iter().any(|name| finding.starts_with(name)));
    findings.retain(|finding| !OTHER_RIGHT.iter().any(|name| finding.starts_with(name)));
    assert!(findings.is_empty(), "{}", findings.join("\n"));
}

impl kit_contract::suite::Stops for Database {
    fn stop_at(&self, door: &Real, nth: u32) {
        door.world.stop.arm(nth);
    }

    async fn restart(&self, _: &Real) {}
}

// Verifies: VER-051, VER-053 (F).
#[tokio::test(flavor = "multi_thread")]
async fn every_change_survives_a_stop_at_each_of_its_boundaries() {
    let bench = &Database;
    let run = kit_contract::suite::stops(bench, OPERATIONS, operations::CASES);
    let mut stopped = Box::pin(run).await;
    stopped.findings.retain(|finding| {
        !SEEDED
            .iter()
            .chain(OTHER_RIGHT)
            .any(|name| finding.starts_with(name))
    });
    assert_eq!(stopped.findings, Vec::<String>::new());
    // Where a change runs in the transaction of its caller, that one is the boundary.
    assert!(stopped.stops >= 40, "{stopped:?}");
}
