// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module passes the checks of its interface on a real database (`suite::run`).

use core::future::Future;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use consent::{ConsentApi, OPERATIONS, op};
use kit_contract::suite::Bench;
use kit_contract::{Body, Call, Declared, Door, Halted, Operation, enter, leave};
use kit_db::Cause;

use crate::stage::situation;
use crate::world::World;

/// Situations in which nothing has been changed, by their name.
type Kept = Arc<Mutex<BTreeMap<String, Vec<(Arc<World>, String)>>>>;

struct Real {
    world: Arc<World>,
    fingerprint: String,
    given: String,
    kept: Kept,
}

/// A situation is used again only if no row of any table differs: most checks end in a refusal
/// or only read.
impl Drop for Real {
    fn drop(&mut self) {
        if fingerprint(&self.world) == self.fingerprint {
            let mut kept = self.kept.lock().unwrap();
            let same = kept.entry(self.given.clone()).or_default();
            same.push((self.world.clone(), self.fingerprint.clone()));
        }
    }
}

fn fingerprint(world: &World) -> String {
    world.db.ask(
        "SELECT md5(string_agg(query_to_xml(
                format('SELECT t::text FROM %I.%I t ORDER BY 1', schemaname, tablename),
                true, false, '')::text, '' ORDER BY schemaname, tablename))
         FROM pg_tables WHERE schemaname NOT IN ('pg_catalog', 'information_schema')",
    )
}

/// From here on every row that is added or changed is counted, the kept answer of a key too:
/// a request that is carried out leaves at least that, one that gets a stored answer leaves
/// nothing. A transaction that is rolled back counts nothing.
fn count_from_now(world: &World) {
    let _ = world.db.ask(
        "CREATE SCHEMA test_effect; CREATE TABLE test_effect.effect (n integer);
         CREATE FUNCTION test_effect.note() RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER
         AS $$ BEGIN INSERT INTO test_effect.effect VALUES (1); RETURN NULL; END $$;
         DO $$ DECLARE t text; BEGIN
           FOR t IN SELECT tablename FROM pg_tables
               WHERE schemaname = 'consent' LOOP
             EXECUTE format('CREATE TRIGGER zz_effect AFTER INSERT OR UPDATE OR DELETE
                 ON consent.%I FOR EACH ROW EXECUTE FUNCTION test_effect.note()', t);
           END LOOP;
         END $$",
    );
}

/// Why a transaction of a call was not completed.
struct Stop(Option<Halted>);

impl From<kit_db::DbError> for Stop {
    fn from(_: kit_db::DbError) -> Self {
        Self(None)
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
                    let answer = module.$method(tx, admitted, request).await;
                    answer.map_err(|refusal| Stop(Some(refusal.pass().into())))
                })
            })
            .await
            .map_err(|stop| stop.0.expect("the database did the work"))?;
        Ok(leave(&answer))
    }};
}

macro_rules! reads {
    ($door:expr, $call:expr, $request:expr, $op:ident, $method:ident) => {{
        let (admitted, request) = enter::<op::$op>($call, $request)?;
        let mut context = $door.world.context();
        let answer = $door
            .world
            .module
            .$method(&mut context, &admitted, request)
            .await
            .map_err(|refusal| Halted::from(refusal.pass()))?;
        Ok(leave(&answer))
    }};
}

impl Door for Real {
    fn operations(&self) -> &'static [Operation] {
        OPERATIONS
    }

    async fn call(&self, call: &Call, operation: &str, request: Body) -> Result<Body, Halted> {
        match operation {
            "Give" => writes!(self, call, request, Give, give),
            "Withdraw" => writes!(self, call, request, Withdraw, withdraw),
            "Check" => reads!(self, call, request, Check, check),
            "List" => reads!(self, call, request, List, list),
            "ListPartnerAccess" => {
                reads!(self, call, request, ListPartnerAccess, list_partner_access)
            }
            "ReportUse" => writes!(self, call, request, ReportUse, report_use),
            "StartPrivacyRequest" => writes!(
                self,
                call,
                request,
                StartPrivacyRequest,
                start_privacy_request
            ),
            "PreviewDeletion" => reads!(self, call, request, PreviewDeletion, preview_deletion),
            "GetPrivacyRequest" => {
                reads!(self, call, request, GetPrivacyRequest, get_privacy_request)
            }
            "ListPrivacyRequests" => reads!(
                self,
                call,
                request,
                ListPrivacyRequests,
                list_privacy_requests
            ),
            "CancelPrivacyRequest" => writes!(
                self,
                call,
                request,
                CancelPrivacyRequest,
                cancel_privacy_request
            ),
            "DecidePrivacyRequest" => writes!(
                self,
                call,
                request,
                DecidePrivacyRequest,
                decide_privacy_request
            ),
            "SubmitPart" => writes!(self, call, request, SubmitPart, submit_part),
            "ConfirmClosed" => writes!(self, call, request, ConfirmClosed, confirm_closed),
            "PlaceHold" => writes!(self, call, request, PlaceHold, place_hold),
            "LiftHold" => writes!(self, call, request, LiftHold, lift_hold),
            "CheckHold" => reads!(self, call, request, CheckHold, check_hold),
            "ListHolds" => reads!(self, call, request, ListHolds, list_holds),
            "GetRetentionReport" => reads!(
                self,
                call,
                request,
                GetRetentionReport,
                get_retention_report
            ),
            "GetRegister" => reads!(self, call, request, GetRegister, get_register),
            "RecordIncident" => writes!(self, call, request, RecordIncident, record_incident),
            "UpdateIncident" => writes!(self, call, request, UpdateIncident, update_incident),
            "ListAffected" => reads!(self, call, request, ListAffected, list_affected),
            "ListIncidents" => reads!(self, call, request, ListIncidents, list_incidents),
            other => panic!("no operation {other}"),
        }
    }
}

#[derive(Default)]
struct Database(Kept);

impl Bench for Database {
    type Door = Real;

    fn stage(&self, given: &str) -> impl Future<Output = Real> + Send {
        let ready = self.0.lock().unwrap().get_mut(given).and_then(Vec::pop);
        let (world, fingerprint) = ready.unwrap_or_else(|| {
            // The changes of a situation cannot move between threads, so they are made here.
            tokio::task::block_in_place(|| {
                let world = tokio::runtime::Handle::current().block_on(situation(given));
                count_from_now(&world);
                let made = fingerprint(&world);
                (Arc::new(world), made)
            })
        });
        core::future::ready(Real {
            world,
            fingerprint,
            given: given.to_owned(),
            kept: self.0.clone(),
        })
    }

    fn effects(&self, door: &Real) -> impl Future<Output = usize> + Send {
        let effects = door.world.db.ask("SELECT count(*) FROM test_effect.effect");
        core::future::ready(effects.parse().unwrap())
    }
}

/// What the suite finds and no change of this module removes: a module delivers its own part
/// only, and who else may call `consent.SubmitPart` is not decided (the note says so). Every
/// sample asks as `consent` for the part of `messages`, so it is refused. The test fails if the
/// list is no longer exact, in either direction.
const UNDECIDED: [&str; 16] = [
    "a part is delivered: WLT-0005 instead of an answer",
    "the same part again: WLT-0005 instead of an answer",
    "a part of an unknown request: refused with WLT-0005 instead of WLT-1510",
    "consent.SubmitPart: the module cards: is declared and refused with WLT-0005",
    "consent.SubmitPart: the module consent: is declared and refused with WLT-0005",
    "consent.SubmitPart: the module insights: is declared and refused with WLT-0005",
    "consent.SubmitPart: the module lending: is declared and refused with WLT-0005",
    "consent.SubmitPart: the module marketplace: is declared and refused with WLT-0005",
    "consent.SubmitPart: the module migration: is declared and refused with WLT-0005",
    "consent.SubmitPart: the module onboarding: is declared and refused with WLT-0005",
    "consent.SubmitPart: the module payments: is declared and refused with WLT-0005",
    "consent.SubmitPart: the module savings: is declared and refused with WLT-0005",
    "consent.SubmitPart: the module support: is declared and refused with WLT-0005",
    "consent.SubmitPart: the module transfers: is declared and refused with WLT-0005",
    "consent.SubmitPart: the bench reports no effect of an answered change",
    "consent.SubmitPart: two at the same time do not get one answer",
];

#[tokio::test(flavor = "multi_thread")]
async fn the_module_passes_the_checks_of_its_interface() {
    let findings = Box::pin(consent::suite::run(&Database::default())).await;
    assert_eq!(findings, UNDECIDED, "{}", findings.join("\n"));
}
