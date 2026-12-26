// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the tests of rights and changes share: signing a change as a browser does, letting a
//! waiting time pass, and writing as the role of the module.

use kit_contract::Code;
use kit_ids::{StaffChangeId, StaffId};
use proofs::StaffContent;
use staff::{
    AssignRoleRequest, AssignRoleResponse, PutRoleRequest, PutRoleResponse, SignChangeRequest,
    StaffScope, op,
};

use crate::world::{Key, PORTAL, Person, World, change, uuid};

pub(crate) const CONSOLE: &str = "https://console.wallet.example";

/// A world in which staff can sign in and act, with two access administrators.
pub(crate) async fn open() -> (World, Person, Person) {
    let world = World::new().await;
    let (a, b) = (world.person("a"), world.person("b"));
    (world, a, b)
}

pub(crate) fn row(person: StaffId) -> String {
    uuid(u128::from_be_bytes(person.to_bytes()))
}

fn bytes_of(hex: &str) -> Vec<u8> {
    let pairs = (0..hex.len()).step_by(2);
    pairs
        .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap())
        .collect()
}

/// The change of an operation that waits for its first signature.
pub(crate) fn newest(world: &World, operation: &str) -> StaffChangeId {
    let hex = world.db.ask(&format!(
        "SELECT replace(c.id::text, '-', '') FROM staff.change AS c WHERE c.op = '{operation}' \
         AND c.state = 'waiting' AND NOT EXISTS (SELECT FROM staff.signature AS s \
         WHERE s.change_id = c.id)"
    ));
    StaffChangeId::from_bytes(bytes_of(&hex).try_into().unwrap()).unwrap()
}

pub(crate) fn content_of(world: &World, id: StaffChangeId) -> StaffContent {
    let hex = world.db.ask(&format!(
        "SELECT encode(signed_content, 'hex') FROM staff.change WHERE id = '{}'",
        uuid(u128::from_be_bytes(id.to_bytes()))
    ));
    StaffContent::read(&bytes_of(&hex)).unwrap()
}

/// Signs the change with this key at this origin and answers the refusal as text.
pub(crate) async fn sign_at(
    world: &World,
    id: StaffChangeId,
    (person, key, origin): (StaffId, &Key, &str),
) -> Result<(), String> {
    let nonce = [3_u8; 32];
    let challenge = content_of(world, id).challenge(&nonce).unwrap();
    let request = SignChangeRequest {
        change_id: id,
        signature: key.sign(challenge.as_bytes(), &nonce, origin, 0x05),
    };
    let admitted = world.by::<op::SignChange>(person, None);
    let done = change!(world, sign_change, admitted, request);
    done.map(drop).map_err(|failed| format!("{failed:?}"))
}

/// The preparer signs in the portal, the approver in the console.
pub(crate) async fn signed_by(world: &World, id: StaffChangeId, first: &Person, second: &Person) {
    sign_at(world, id, (first.id, &first.keys[0], PORTAL))
        .await
        .unwrap();
    sign_at(world, id, (second.id, &second.keys[0], CONSOLE))
        .await
        .unwrap();
}

/// What only time does: the waiting time of every approved change has passed.
pub(crate) fn waited(world: &World) {
    world.arrange(
        "ALTER TABLE staff.change DISABLE TRIGGER guard_change; \
         UPDATE staff.change SET approved_at = approved_at - interval '25 hours', \
             acts_at = acts_at - interval '25 hours', prepared_at = prepared_at - interval \
             '25 hours', expires_at = expires_at - interval '1 hour' WHERE state = 'approved'; \
         ALTER TABLE staff.change ENABLE ALWAYS TRIGGER guard_change",
    );
}

pub(crate) fn codes(words: &[&str]) -> Vec<Code> {
    words.iter().map(|w| Code::parse(w).unwrap()).collect()
}

pub(crate) fn role_request(code: &str, rights: &[&str]) -> PutRoleRequest {
    PutRoleRequest {
        code: Code::parse(code).unwrap(),
        rights: codes(rights),
        etag: None,
    }
}

pub(crate) fn assign_request(person: StaffId, role: &str) -> AssignRoleRequest {
    let today = |days: i64| {
        let now = kit_ids::Clock::now(&kit_ids::SystemClock).unix_millis();
        let at = kit_ids::Instant::from_unix_millis(now + days * 86_400_000).unwrap();
        kit_ids::CalendarDate::parse(&at.to_string()[..10]).unwrap()
    };
    AssignRoleRequest {
        person_id: person,
        role_code: Code::parse(role).unwrap(),
        scope: StaffScope {
            units: Vec::new(),
            places: Vec::new(),
            amount_step: None,
        },
        from: today(-1),
        until: today(90),
    }
}

pub(crate) async fn put_role(
    world: &World,
    by: (&Person, &Person),
    request: PutRoleRequest,
) -> Result<PutRoleResponse, String> {
    let admitted = world.by::<op::PutRole>(by.0.id, Some(by.1.id));
    change!(world, put_role, admitted, request).map_err(|failed| format!("{failed:?}"))
}

pub(crate) async fn assign(
    world: &World,
    by: (&Person, &Person),
    request: AssignRoleRequest,
) -> Result<AssignRoleResponse, String> {
    let admitted = world.by::<op::AssignRole>(by.0.id, Some(by.1.id));
    change!(world, assign_role, admitted, request).map_err(|failed| format!("{failed:?}"))
}

/// A role made as the institution makes it: proposed, signed twice, waited for, applied.
pub(crate) async fn role(world: &World, by: (&Person, &Person), code: &str, rights: &[&str]) {
    put_role(world, by, role_request(code, rights))
        .await
        .unwrap();
    signed_by(world, newest(world, "staff.PutRole"), by.0, by.1).await;
    waited(world);
    put_role(world, by, role_request(code, rights))
        .await
        .unwrap();
}

/// A statement as the role of the module, in a transaction with a cause.
pub(crate) fn as_module(world: &World, statement: &str) -> Result<String, String> {
    let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'staff.SuspendPerson', \
                 '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
    let role = "SET LOCAL ROLE staff_write";
    world
        .db
        .psql("staff", &["BEGIN", cause, role, statement, "COMMIT"])
}

/// The same as the owner of the schema, which only the triggers and checks still hold back.
pub(crate) fn as_owner(world: &World, statement: &str) -> Result<String, String> {
    let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'staff.SuspendPerson', \
                 '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
    world
        .db
        .psql("postgres", &["BEGIN", cause, statement, "COMMIT"])
}

/// The database has refused with exactly this code and, where given, this text.
pub(crate) fn refused_with(done: Result<String, String>, code: &str, text: &str) {
    let error = done.unwrap_err();
    assert!(error.contains(code) && error.contains(text), "{error}");
}

pub(crate) fn held(world: &World, person: StaffId, right: &str) -> bool {
    let found = world.db.ask(&format!(
        "SELECT staff.holds('{}', ARRAY['{right}'], NULL, NULL, NULL, NULL)",
        row(person)
    ));
    found == "t"
}

// Verifies: STF-020.
#[tokio::test(flavor = "multi_thread")]
async fn a_signature_of_a_change_with_a_counter_that_does_not_rise_is_refused() {
    let (world, first, second) = open().await;
    let request = role_request("reader", &["wallet.party.search"]);
    put_role(&world, (&first, &second), request).await.unwrap();
    let change = newest(&world, "staff.PutRole");
    // The key has been used with a higher counter than the one of this signature: a copy.
    let used = format!(
        "UPDATE staff.credential SET sign_count = 4000000000 WHERE person_id = '{}'",
        row(first.id)
    );
    as_owner(&world, &used).unwrap();
    let signed = sign_at(&world, change, (first.id, &first.keys[0], PORTAL)).await;
    assert!(signed.unwrap_err().contains("WLT-"));
    assert_eq!(world.db.ask("SELECT count(*) FROM staff.signature"), "0");
}
