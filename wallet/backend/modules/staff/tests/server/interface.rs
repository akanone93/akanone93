// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The real module under the checks of its interface. The bench seeds one situation, puts the
//! caller of the suite in the place of the person of the samples and signs with test keys. What
//! does not pass stands by name in `suite.txt`; a new or a gone finding fails the test.

use core::future::Future;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, Once, OnceLock};

use kit_contract::suite::Bench;
use kit_contract::testing::{OTHER_STAFF, STAFF};
use kit_contract::{Body, Call, Declared, Door, Halted, Operation, enter, leave};
use kit_db::Cause;
use kit_ids::{SessionId, StaffChangeId, StaffId};
use proofs::{Effect, Hash, StaffContent, StaffKind, Word};
use serde_json::Value;
use staff::{OPERATIONS, StaffApi, StaffGroup, op};

use crate::world::{Key, Person, World, base64, hex, sealed_text, uuid};

/// The second signer of the suite.
const SECOND: &str = "stf_01jv000000e00800000000000k";
/// The persons of the samples: the caller, the subject, the engineer, the second signer.
const SAMPLE: [&str; 4] = [
    "stf_01m8qedc00e008000000000001",
    "stf_01m8qedc00e008000000000002",
    "stf_01m8qedc00e008000000000003",
    "stf_01m8qedc00e008000000000004",
];
const CHANGE: &str = "chg_01m8qedc00e008000000000001";
const ASSIGNMENT: &str = "01941f29-7c00-7000-8000-000000000002";
/// The procedure of the samples and the delivered one that stands for it.
const PROCEDURE: (&str, &str) = ("repeat_day_closing", "day.repeat");
const CELL_SHOWN: &str = "cel_01m8qedc00e008000000000001";
/// The digest that the samples show for their content.
const SHOWN: &str = "a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3a3";

/// The genuine keys that stand for the placeholders of the samples.
#[derive(Default)]
struct Keys(Mutex<BTreeMap<String, String>>);

impl Keys {
    fn entry(&self, shown: &str) -> String {
        let mut keys = self.0.lock().unwrap();
        let made = || base64(&Key::new(shown).public()).as_str().to_owned();
        keys.entry(shown.to_owned()).or_insert_with(made).clone()
    }

    fn all(&self) -> Vec<(String, String)> {
        self.0.lock().unwrap().clone().into_iter().collect()
    }
}

fn row(bytes: [u8; 16]) -> String {
    uuid(u128::from_be_bytes(bytes))
}

fn person(id: &str) -> StaffId {
    StaffId::parse(id).unwrap()
}

struct Real {
    world: World,
    given: String,
    caller: Person,
    arranged: Once,
    keys: Keys,
    /// One signature for a door, so that a repeated request is the same request.
    signature: OnceLock<Value>,
}

impl Real {
    /// The persons, a session, a role with its assignment, a review and a waiting change.
    fn stage(world: World, given: &str) -> Self {
        let caller = world.at_once(|| Self::seed(&world, given));
        Self {
            world,
            given: given.to_owned(),
            caller,
            arranged: Once::new(),
            keys: Keys::default(),
            signature: OnceLock::new(),
        }
    }

    fn seed(world: &World, given: &str) -> Person {
        let cell = StaffGroup::Cell;
        let caller = world.seated(person(STAFF), "caller", cell);
        world.seated(person(SECOND), "second", cell);
        world.seated(person(OTHER_STAFF), "other", cell);
        let group = match given {
            "the role belongs to another group" => StaffGroup::Guard,
            _ => cell,
        };
        let subject = world.seated(person(SAMPLE[1]), "subject", group);
        Self::describe(world, subject.id);
        world.seated(person(SAMPLE[2]), "engineer", cell);
        let one = row(person(STAFF).to_bytes());
        let session = SessionId::parse("ses_01m8qedc00e008000000000001").unwrap();
        world.arrange(&format!(
            "INSERT INTO staff.session (id, person_id, credential_id, browser_key, network, \
             started_at, last_seen_at, ends_at) SELECT '{}', '{one}', k.id, sha256('k'), \
             'office', now(), now(), now() + interval '8 hours' FROM staff.credential AS k \
             WHERE k.person_id = '{one}' LIMIT 1",
            row(session.to_bytes())
        ));
        Self::change(world);
        caller
    }

    /// The content of the waiting change of the samples.
    fn content() -> StaffContent {
        let millis = |m| proofs::Instant::from_millis(m).unwrap();
        StaffContent {
            kind: StaffKind::Access,
            op: Word::read("staff.AssignRole").unwrap(),
            reference: Word::read("finance_operator:1").unwrap(),
            digest: Hash::of(b"sample"),
            effect: Effect::Loosens,
            amount: None,
            currency: None,
            to: None,
            not_before: millis(0),
            expires: millis(4_000_000_000_000),
        }
    }

    /// The subject as the samples show a person.
    fn describe(world: &World, id: StaffId) {
        let of = |column, clear| sealed_text(id.to_bytes(), column, clear);
        world.arrange(&format!(
            "UPDATE staff.person SET name_sealed = '\\x{}', work_email_sealed = '\\x{}', \
             work_phone_sealed = '\\x{}', unit = 'finance', place = 'head_office', \
             directory_ref = NULL WHERE id = '{}'",
            of("name", "Sample Person"),
            of("work_email", "person@institution.test"),
            of("work_phone", "+10000000000"),
            row(id.to_bytes()),
        ));
    }

    fn change(world: &World) {
        let id = StaffChangeId::parse(CHANGE).unwrap().to_bytes();
        let signed = hex(Self::content().write().unwrap().as_bytes());
        let reason = sealed_text(id, "reason", "New task in the unit");
        world.arrange(&format!(
            "INSERT INTO staff.change (id, module, kind, op, ref, digest, content, \
             signed_content, effect, class, prepared_by, prepared_at, reason_sealed, party_ids, \
             expires_at, state) VALUES ('{}', 'staff', 'access', 'staff.AssignRole', \
             'finance_operator:1', sha256('sample'), 'sample', '\\x{signed}', 'loosens', 4, \
             '{}', now(), '\\x{reason}', '{{}}', now() + interval '72 hours', 'waiting')",
            row(id),
            row(person(STAFF).to_bytes()),
        ));
    }

    /// A role of the samples with its assignment and the review of it.
    fn role(&self) {
        let subject = row(person(SAMPLE[1]).to_bytes());
        self.world.arrange(
            "INSERT INTO staff.role (code, rights, change_id) VALUES ('finance_operator', \
             '{wallet.staff.view}', gen_random_uuid())",
        );
        // Somebody of another group cannot hold the role, only be proposed for it.
        if self.given == "the role belongs to another group" {
            return;
        }
        self.world.arrange(&format!(
            "INSERT INTO staff.assignment (id, person_id, role_code, rights, units, places, \
             from_date, until_date, change_id) VALUES ('{ASSIGNMENT}', '{subject}', \
             'finance_operator', '{{wallet.staff.view}}', '{{}}', '{{}}', current_date - 1, \
             current_date + 100, gen_random_uuid())"
        ));
        self.world.arrange(&format!(
            "INSERT INTO staff.assignment_right (assignment_id, person_id, right_name) VALUES \
             ('{ASSIGNMENT}', '{subject}', 'wallet.staff.view')"
        ));
        self.world.arrange(&format!(
            "INSERT INTO staff.review (id, assignment_id, right_name, person_id, unit, due_at) \
             VALUES ('01941f29-7c00-7000-8000-000000000003', '{ASSIGNMENT}', \
             'wallet.staff.view', '{subject}', 'u', now() + interval '10 days')"
        ));
    }

    /// The state that the situation names, with the rights of the operation for the callers.
    fn arrange(&self, operation: &str) {
        let found = OPERATIONS.iter().find(|o| o.name == operation).unwrap();
        let mut rights: Vec<&str> = found.of_staff().collect();
        // Who works on changes holds the right that prepares and signs that of the samples.
        if operation.ends_with("Change") || operation == "ListChanges" {
            rights = vec!["wallet.staff.rights"];
        }
        if self.given != "managed computers are required and the computer is unknown" {
            self.world.without_computers(1, &[]);
        }
        if operation != "PutRole" {
            self.role();
        }
        if operation == "ResumePerson" {
            self.world.arrange(&format!(
                "UPDATE staff.person SET state = 'suspended' WHERE id = '{}'",
                row(person(SAMPLE[1]).to_bytes())
            ));
        }
        if !rights.is_empty() && self.given != "the caller has no role with the right" {
            for who in [STAFF, SECOND] {
                self.world.grant(person(who), "of_the_caller", &rights);
            }
        }
        let subject = row(person(SAMPLE[1]).to_bytes());
        let caller = row(person(STAFF).to_bytes());
        match self.given.as_str() {
            "the review is about the caller" => self.world.arrange(&format!(
                "UPDATE staff.review SET assignment_id = r.assignment_id, right_name = \
                 r.right_name, person_id = r.person_id FROM staff.assignment_right AS r \
                 WHERE r.person_id = '{caller}' AND r.right_name = 'wallet.staff.review'"
            )),
            "the key has ended" => self.world.arrange(&format!(
                "UPDATE staff.credential SET state = 'ended' WHERE person_id = '{caller}'"
            )),
            "the change has expired" => self.world.arrange(
                "ALTER TABLE staff.change DISABLE TRIGGER guard_change; \
                 UPDATE staff.change SET prepared_at = now() - interval '73 hours', \
                 expires_at = now() - interval '1 hour'; \
                 ALTER TABLE staff.change ENABLE ALWAYS TRIGGER guard_change",
            ),
            "the lists are older than staff.listAge" => {
                let old = self.world.clock_back(3600);
                self.world
                    .parts
                    .settings
                    .lock()
                    .unwrap()
                    .as_mut()
                    .unwrap()
                    .read_at = old;
            }
            "the person has declared the relative" => self.world.arrange(&format!(
                "INSERT INTO staff.relative (person_id, party_id) VALUES ('{subject}', \
                 '{}')",
                row(kit_ids::PartyId::parse("pty_01m8qedc00e008000000000002")
                    .unwrap()
                    .to_bytes())
            )),
            "the session has ended" => self
                .world
                .arrange("UPDATE staff.session SET ended_at = now()"),
            "the person is suspended" => self.world.arrange(&format!(
                "UPDATE staff.person SET state = 'suspended' WHERE id = '{subject}'"
            )),
            _ => {}
        }
    }

    /// The request of a sample as the real parts would send it.
    fn genuine(&self, operation: &str, request: &Value) -> Value {
        let mut text = request.to_string();
        text = text.replace(SAMPLE[0], STAFF).replace(SAMPLE[3], SECOND);
        let mut request: Value = serde_json::from_str(&text).unwrap();
        if operation == "PrepareChange" && request["digest"] == SHOWN {
            let real = hex(Hash::of(b"sample").as_bytes());
            request["digest"] = Value::String(real);
        }
        if operation == "RequestEmergency" && request["procedure"] == PROCEDURE.0 {
            request["procedure"] = Value::String(PROCEDURE.1.to_owned());
        }
        if request.get("cellId").is_some() {
            request["cellId"] = Value::String(self.world.cell().to_string());
        }
        // The samples show no key; a genuine one of the test stands in its place.
        for field in ["browserKey", "publicKey"] {
            if let Some(shown) = request.get(field).and_then(Value::as_str) {
                let key = self.keys.entry(shown);
                request[field] = Value::String(key);
            }
        }
        if operation == "SignChange" {
            let mut content = Self::content();
            if self.given == "the signature covers another digest" {
                content.digest = Hash::of(b"other");
            }
            let signature = self
                .signature
                .get_or_init(|| kit_contract::Wire::write(&self.caller.keys[0].approve(&content)));
            request["signature"] = signature.clone();
        }
        request
    }

    /// The answer with the persons and the digest of the samples.
    fn shown(&self, answer: &Body) -> Body {
        let real = hex(Hash::of(b"sample").as_bytes());
        let text = answer.clone().into_value().to_string();
        let mut text = text
            .replace(STAFF, SAMPLE[0])
            .replace(SECOND, SAMPLE[3])
            .replace(PROCEDURE.1, PROCEDURE.0)
            .replace(&self.world.cell().to_string(), CELL_SHOWN)
            .replace(&real, SHOWN);
        for (shown, genuine) in self.keys.all() {
            text = text.replace(&genuine, &shown);
        }
        Body::new(serde_json::from_str(&text).unwrap())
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
                    let answer = StaffApi::$method(module, tx, admitted, request).await;
                    answer.map_err(|refusal| Stop(Some(Halted::from(refusal.pass()))))
                })
            })
            .await
            .map_err(|stop: Stop| stop.0.unwrap())?;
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
        let mut context = $door.world.context();
        let answer = StaffApi::$method(&$door.world.module, &mut context, &admitted, request)
            .await
            .map_err(|refusal| Halted::from(refusal.pass()))?;
        Ok(leave(&answer))
    }};
}

macro_rules! acts {
    ($door:expr, $call:expr, $request:expr, $op:ident, $method:ident) => {{
        let (admitted, request) = enter::<op::$op>($call, $request)?;
        let mut context = $door.world.context();
        let answer = StaffApi::$method(&$door.world.module, &mut context, &admitted, request)
            .await
            .map_err(Halted::from)?;
        Ok(leave(&answer))
    }};
}

impl Real {
    async fn people(&self, call: &Call, operation: &str, request: Body) -> Result<Body, Halted> {
        match operation {
            "BeginSignIn" => acts!(self, call, request, BeginSignIn, begin_sign_in),
            "FinishSignIn" => acts!(self, call, request, FinishSignIn, finish_sign_in),
            "RenewToken" => acts!(self, call, request, RenewToken, renew_token),
            "EndSession" => writes!(self, call, request, EndSession, end_session),
            "ListSessions" => answers!(self, call, request, ListSessions, list_sessions),
            "StartDisplay" => writes!(self, call, request, StartDisplay, start_display),
            "ListPeople" => answers!(self, call, request, ListPeople, list_people),
            "GetPerson" => answers!(self, call, request, GetPerson, get_person),
            "InvitePerson" => writes!(self, call, request, InvitePerson, invite_person),
            "ActivatePerson" => writes!(self, call, request, ActivatePerson, activate_person),
            "ResumePerson" => writes!(self, call, request, ResumePerson, resume_person),
            "SuspendPerson" => writes!(self, call, request, SuspendPerson, suspend_person),
            "EndPerson" => writes!(self, call, request, EndPerson, end_person),
            "AddKey" => writes!(self, call, request, AddKey, add_key),
            "EndKey" => writes!(self, call, request, EndKey, end_key),
            "DeclareRelative" => writes!(self, call, request, DeclareRelative, declare_relative),
            "ConfirmRelative" => writes!(self, call, request, ConfirmRelative, confirm_relative),
            other => Box::pin(self.rights(call, other, request)).await,
        }
    }

    async fn rights(&self, call: &Call, operation: &str, request: Body) -> Result<Body, Halted> {
        match operation {
            "PutRole" => writes!(self, call, request, PutRole, put_role),
            "AssignRole" => writes!(self, call, request, AssignRole, assign_role),
            "EndAssignment" => writes!(self, call, request, EndAssignment, end_assignment),
            "PrepareChange" => writes!(self, call, request, PrepareChange, prepare_change),
            "SignChange" => writes!(self, call, request, SignChange, sign_change),
            "ObjectChange" => writes!(self, call, request, ObjectChange, object_change),
            "WithdrawChange" => writes!(self, call, request, WithdrawChange, withdraw_change),
            "ListChanges" => answers!(self, call, request, ListChanges, list_changes),
            "GetChange" => answers!(self, call, request, GetChange, get_change),
            "GetLists" => answers!(self, call, request, GetLists, get_lists),
            "WatchLists" => answers!(self, call, request, WatchLists, watch_lists),
            "RequestEmergency" => {
                writes!(self, call, request, RequestEmergency, request_emergency)
            }
            "ApproveEmergency" => {
                writes!(self, call, request, ApproveEmergency, approve_emergency)
            }
            "CheckEmergency" => writes!(self, call, request, CheckEmergency, check_emergency),
            "ListReviews" => answers!(self, call, request, ListReviews, list_reviews),
            "DecideReview" => writes!(self, call, request, DecideReview, decide_review),
            "PutClient" => writes!(self, call, request, PutClient, put_client),
            "ListRoles" => answers!(self, call, request, ListRoles, list_roles),
            "ListClients" => answers!(self, call, request, ListClients, list_clients),
            "ListEmergencies" => {
                answers!(self, call, request, ListEmergencies, list_emergencies)
            }
            _ => Err(Halted::from(kit_errors::GeneralError::NotFound)),
        }
    }
}

impl Door for Real {
    fn operations(&self) -> &'static [Operation] {
        OPERATIONS
    }

    async fn call(&self, call: &Call, operation: &str, request: Body) -> Result<Body, Halted> {
        self.arranged
            .call_once(|| self.world.at_once(|| self.arrange(operation)));
        let request = Body::new(self.genuine(operation, &request.into_value()));
        let answer = Box::pin(self.people(call, operation, request)).await?;
        Ok(self.shown(&answer))
    }
}

struct Database;

impl Bench for Database {
    type Door = Real;

    fn stage(&self, given: &str) -> impl Future<Output = Real> + Send {
        let given = given.to_owned();
        async move { Real::stage(World::new().await, &given) }
    }

    fn effects(&self, door: &Real) -> impl Future<Output = usize> + Send {
        // Kept answers, and what the operations of the sign-in leave, which keep none.
        let kept = door.world.db.ask(
            "SELECT (SELECT count(*) FROM staff.request) + (SELECT count(*) FROM \
             staff.ceremony) + (SELECT count(*) FROM staff.session WHERE last_seen_at > \
             started_at)",
        );
        core::future::ready(kept.trim().parse().unwrap())
    }
}

// Verifies: STF-021, STF-030.
#[tokio::test(flavor = "multi_thread")]
async fn the_real_module_under_the_checks_of_its_interface() {
    let found: BTreeSet<String> = Box::pin(staff::suite::run(&Database))
        .await
        .into_iter()
        .collect();
    let list: BTreeSet<String> = include_str!("suite.txt")
        .lines()
        .filter(|line| !line.starts_with('#') && !line.is_empty())
        .map(str::to_owned)
        .collect();
    let new: Vec<_> = found.difference(&list).collect();
    let gone: Vec<_> = list.difference(&found).collect();
    assert!(
        new.is_empty() && gone.is_empty(),
        "new: {new:#?}\ngone: {gone:#?}"
    );
}
