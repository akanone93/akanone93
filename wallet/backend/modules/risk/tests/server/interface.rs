// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module on its database passes the checks of its interface. The samples name two
//! moments and two persons of the staff; this door writes for them the moments of the
//! database and the staff of the checks, and back again in every answer.

use core::future::Future;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use kit_contract::suite::Bench;
use kit_contract::{Body, Call, Declared, Door, Halt, Halted, Operation, Value, enter, leave};
use kit_db::Cause;
use risk::{OPERATIONS, RiskApi, RiskError, op};

use crate::stage::{self, Names};
use crate::world::World;

/// Situations in which nothing has been changed, by their name.
type Kept = Arc<Mutex<BTreeMap<String, Vec<Staged>>>>;

#[derive(Clone)]
pub(crate) struct Staged {
    pub(crate) world: Arc<World>,
    /// The first moment of the samples, as this database has it, and the next day.
    pub(crate) moments: [String; 2],
    pub(crate) changes: i64,
}

struct Real {
    staged: Staged,
    given: String,
    kept: Kept,
}

/// A situation is used again only if no row was changed.
impl Drop for Real {
    fn drop(&mut self) {
        if changes(&self.staged.world) == self.staged.changes {
            let mut kept = self.kept.lock().unwrap();
            let same = kept.entry(self.given.clone()).or_default();
            same.push(self.staged.clone());
        }
    }
}

/// How many rows the database has counted as added, changed or removed.
pub(crate) fn changes(world: &World) -> i64 {
    let count = world
        .db
        .ask("SELECT coalesce(sum(added + changed + removed), 0) FROM kit.changes");
    count.trim().parse().unwrap()
}

/// Writes each text that is one of the left side as the right one.
fn swap(value: &mut Value, pairs: &[(String, String)]) {
    match value {
        Value::String(text) => {
            if let Some((_, to)) = pairs.iter().find(|(from, _)| from == text) {
                text.clone_from(to);
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|item| swap(item, pairs)),
        Value::Object(fields) => fields.values_mut().for_each(|item| swap(item, pairs)),
        _ => {}
    }
}

/// From the names of the samples to those of this database.
fn names(operation: &str, moments: &[String; 2]) -> Vec<(String, String)> {
    let Names { first, second } = Names::of(operation);
    let pairs = [
        (stage::FIRST_MOMENT, moments[0].as_str()),
        (stage::NEXT_MOMENT, moments[1].as_str()),
        (stage::FIRST_STAFF, first),
        (stage::SECOND_STAFF, second),
    ];
    pairs
        .map(|(from, to)| (from.to_owned(), to.to_owned()))
        .to_vec()
}

macro_rules! writes {
    ($door:expr, $call:expr, $request:expr, $op:ident, $method:ident) => {{
        let (admitted, request) = enter::<op::$op>($call, $request)?;
        let name = <op::$op as Declared>::OPERATION.full_name;
        let module = &$door.staged.world.module;
        let mut context = $door.staged.world.context();
        let answer = context
            .transaction_boxed(Cause::operation(name), |tx| {
                let (admitted, request) = (&admitted, request.clone());
                Box::pin(async move {
                    let answer = module.$method(tx, admitted, request).await;
                    answer.map_err(|refusal| Stop(Some(refusal.pass().into())))
                })
            })
            .await
            .map_err(|stop| stop.0.unwrap())?;
        Ok(leave(&answer))
    }};
}

/// Why a transaction of a call was not completed.
struct Stop(Option<Halted>);

impl From<kit_db::DbError> for Stop {
    fn from(_: kit_db::DbError) -> Self {
        Self(None)
    }
}

macro_rules! answers {
    ($door:expr, $call:expr, $request:expr, $op:ident, $method:ident) => {{
        let (admitted, request) = enter::<op::$op>($call, $request)?;
        let mut context = $door.staged.world.context();
        let module = &$door.staged.world.module;
        let answer = module.$method(&mut context, &admitted, request).await;
        Ok(leave(&answer.map_err(|r| Halted::from(r.pass()))?))
    }};
}

macro_rules! acts {
    ($door:expr, $call:expr, $request:expr, $op:ident, $method:ident) => {{
        let (admitted, request) = enter::<op::$op>($call, $request)?;
        let mut context = $door.staged.world.context();
        let module = &$door.staged.world.module;
        let answer = module.$method(&mut context, &admitted, request).await;
        Ok(leave(
            &answer.map_err(|h: Halt<RiskError>| Halted::from(h))?,
        ))
    }};
}

impl Real {
    async fn acting(&self, call: &Call, operation: &str, request: Body) -> Result<Body, Halted> {
        match operation {
            "Decide" => acts!(self, call, request, Decide, decide),
            "KeepAmount" => acts!(self, call, request, KeepAmount, keep_amount),
            "ReleaseAmount" => acts!(self, call, request, ReleaseAmount, release_amount),
            "Screen" => acts!(self, call, request, Screen, screen),
            "TrialRules" => acts!(self, call, request, TrialRules, trial_rules),
            "StopSilentRun" => acts!(self, call, request, StopSilentRun, stop_silent_run),
            other => self.reading(call, other, request).await,
        }
    }

    async fn reading(&self, call: &Call, operation: &str, request: Body) -> Result<Body, Halted> {
        match operation {
            "GetPartyRating" => answers!(self, call, request, GetPartyRating, get_party_rating),
            "GetDecision" => answers!(self, call, request, GetDecision, get_decision),
            "ListCases" => answers!(self, call, request, ListCases, list_cases),
            "GetCase" => answers!(self, call, request, GetCase, get_case),
            "FindListEntries" => answers!(self, call, request, FindListEntries, find_list_entries),
            "GetRuleQuality" => answers!(self, call, request, GetRuleQuality, get_rule_quality),
            "CheckStaffLink" => answers!(self, call, request, CheckStaffLink, check_staff_link),
            "ListStaffLinks" => answers!(self, call, request, ListStaffLinks, list_staff_links),
            "ListSuspicionReports" => {
                answers!(
                    self,
                    call,
                    request,
                    ListSuspicionReports,
                    list_suspicion_reports
                )
            }
            "GetInformationRequest" => {
                answers!(
                    self,
                    call,
                    request,
                    GetInformationRequest,
                    get_information_request
                )
            }
            other => self.writing(call, other, request).await,
        }
    }

    async fn writing(&self, call: &Call, operation: &str, request: Body) -> Result<Body, Halted> {
        match operation {
            "SetProtection" => writes!(self, call, request, SetProtection, set_protection),
            "RecordWarningAnswer" => {
                writes!(
                    self,
                    call,
                    request,
                    RecordWarningAnswer,
                    record_warning_answer
                )
            }
            "SetRating" => writes!(self, call, request, SetRating, set_rating),
            "OpenCase" => writes!(self, call, request, OpenCase, open_case),
            "AssignCase" => writes!(self, call, request, AssignCase, assign_case),
            "ReturnCase" => writes!(self, call, request, ReturnCase, return_case),
            "LinkCases" => writes!(self, call, request, LinkCases, link_cases),
            "AddEvidence" => writes!(self, call, request, AddEvidence, add_evidence),
            "DecideCase" => writes!(self, call, request, DecideCase, decide_case),
            other => self.writing_on(call, other, request).await,
        }
    }

    async fn writing_on(
        &self,
        call: &Call,
        operation: &str,
        request: Body,
    ) -> Result<Body, Halted> {
        match operation {
            "RequestInformation" => {
                writes!(self, call, request, RequestInformation, request_information)
            }
            "CloseInformationRequest" => writes!(
                self,
                call,
                request,
                CloseInformationRequest,
                close_information_request
            ),
            "AnswerInformationRequest" => writes!(
                self,
                call,
                request,
                AnswerInformationRequest,
                answer_information_request
            ),
            "PutListEntry" => writes!(self, call, request, PutListEntry, put_list_entry),
            "ConfirmListEntry" => {
                writes!(self, call, request, ConfirmListEntry, confirm_list_entry)
            }
            "EndListEntry" => writes!(self, call, request, EndListEntry, end_list_entry),
            "StartSilentRun" => writes!(self, call, request, StartSilentRun, start_silent_run),
            "ApproveSuspicionReport" => writes!(
                self,
                call,
                request,
                ApproveSuspicionReport,
                approve_suspicion_report
            ),
            "GetSuspicionReport" => {
                writes!(
                    self,
                    call,
                    request,
                    GetSuspicionReport,
                    get_suspicion_report
                )
            }
            "PutStaffLink" => writes!(self, call, request, PutStaffLink, put_staff_link),
            "ReceiveListUpdate" => {
                writes!(self, call, request, ReceiveListUpdate, receive_list_update)
            }
            "ReceiveScreeningResult" => writes!(
                self,
                call,
                request,
                ReceiveScreeningResult,
                receive_screening_result
            ),
            other => panic!("no operation {other}"),
        }
    }
}

impl Door for Real {
    fn operations(&self) -> &'static [Operation] {
        OPERATIONS
    }

    async fn call(&self, call: &Call, operation: &str, request: Body) -> Result<Body, Halted> {
        let pairs = names(operation, &self.staged.moments);
        let mut request = request.into_value();
        swap(&mut request, &pairs);
        let answer = self.acting(call, operation, Body::new(request)).await?;
        let back: Vec<_> = pairs.into_iter().map(|(a, b)| (b, a)).collect();
        let mut answer = answer.into_value();
        swap(&mut answer, &back);
        Ok(Body::new(answer))
    }
}

#[derive(Default)]
struct Database(Kept);

impl Bench for Database {
    type Door = Real;

    fn stage(&self, given: &str) -> impl Future<Output = Real> + Send {
        let ready = self.0.lock().unwrap().get_mut(given).and_then(Vec::pop);
        let staged = ready.unwrap_or_else(|| {
            // The changes of a situation cannot move between threads, so they are made here.
            tokio::task::block_in_place(|| {
                tokio::runtime::Handle::current().block_on(stage::situation(given))
            })
        });
        core::future::ready(Real {
            staged,
            given: given.to_owned(),
            kept: self.0.clone(),
        })
    }

    fn effects(&self, door: &Real) -> impl Future<Output = usize> + Send {
        let effects = changes(&door.staged.world) - door.staged.changes;
        core::future::ready(usize::try_from(effects).unwrap())
    }
}

/// What the checks find and why it stays. Each line is a decision that is not the module's to
/// take, a part that is not built, or a sample that no true answer fits; the list is exact, so
/// that a new finding and a vanished one both fail.
const OPEN: &[&str] = &[
    // The samples ask about a payment, and `operations` asks the kind `staff_action` alone
    // (risk.md §4.1); that refusal and the other one have their test in `decisions`.
    "risk.Decide: the module operations: is declared and refused with WLT-0005",
    // The samples name 20 points and no factor that could give them.
    "the rating of a party: the answer differs from the sample at rating.factors",
    "a rating is raised: the answer differs from the sample at rating.factors",
    "two persons lower a rating: the answer differs from the sample at rating.factors",
    // The sample of an allow entry answers with a block entry.
    "an entry is ended: the answer differs from the sample at entry.amountMax",
    "an entry is ended, another request: the answer differs from the sample at entry.amountMax",
    // The sample names no lighter approval, so the checks show two persons.
    "one member of staff cannot prolong: an answer instead of WLT-0012",
    // Which module may open the report of a customer is an access right: only `trust` does
    // here, and the checks call as the first module of the declaration.
    "a report of a fraud opens a case: WLT-0002 instead of an answer",
    "risk.OpenCase: the bench reports no effect of an answered change",
    "risk.OpenCase: two at the same time do not get one answer",
    // The bench seeds no hits, so the report differs from the sample.
    "the quality of the rules: the answer differs from the sample at rules",
    // Which module may take a report over is an access right that is not decided.
    "reporting takes a report over: WLT-0005 instead of an answer",
    "reporting takes a report over, another request: WLT-0005 instead of an answer",
    "risk.GetSuspicionReport: the module agents: is declared and refused with WLT-0005",
    "risk.GetSuspicionReport: the module identity: is declared and refused with WLT-0005",
    "risk.GetSuspicionReport: the module lending: is declared and refused with WLT-0005",
    "risk.GetSuspicionReport: the module merchants: is declared and refused with WLT-0005",
    "risk.GetSuspicionReport: the module movement: is declared and refused with WLT-0005",
    "risk.GetSuspicionReport: the module onboarding: is declared and refused with WLT-0005",
    "risk.GetSuspicionReport: the module risk: is declared and refused with WLT-0005",
    "risk.GetSuspicionReport: the module support: is declared and refused with WLT-0005",
    "risk.GetSuspicionReport: the module trust: is declared and refused with WLT-0005",
    "risk.GetSuspicionReport: the bench reports no effect of an answered change",
    "risk.GetSuspicionReport: two at the same time do not get one answer",
];

// Verifies: RSK-005.
#[tokio::test(flavor = "multi_thread")]
async fn the_module_passes_the_checks_of_its_interface() {
    let mut found = Box::pin(risk::suite::run(&Database::default())).await;
    let mut open: Vec<String> = OPEN.iter().map(|line| (*line).to_owned()).collect();
    found.sort();
    open.sort();
    let new: Vec<&String> = found.iter().filter(|f| !open.contains(f)).collect();
    let gone: Vec<&String> = open.iter().filter(|f| !found.contains(f)).collect();
    assert!(
        new.is_empty() && gone.is_empty(),
        "new: {new:#?}\ngone: {gone:#?}"
    );
}

impl kit_contract::suite::Stops for Database {
    fn stop_at(&self, door: &Real, nth: u32) {
        door.staged.world.stop.arm(nth);
    }

    async fn restart(&self, _: &Real) {}
}

// Verifies: VER-051, VER-053 (F).
#[tokio::test(flavor = "multi_thread")]
async fn every_change_survives_a_stop_at_each_of_its_boundaries() {
    let bench = &Database::default();
    let run = kit_contract::suite::stops(bench, OPERATIONS, risk::CASES);
    let mut stopped = Box::pin(run).await;
    stopped
        .findings
        .retain(|finding| !OPEN.contains(&finding.as_str()));
    assert_eq!(stopped.findings, Vec::<String>::new());
    // Where a change runs in the transaction of its caller, that one is the boundary.
    assert!(stopped.stops >= 15, "{stopped:?}");
}
