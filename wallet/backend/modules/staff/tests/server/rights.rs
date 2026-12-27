// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Rights, signed lists and changes with signatures, and what somebody would try against them.

use kit_contract::{Code, Hash, PersonalText};
use kit_ids::StaffId;
use staff::{
    EndAssignmentRequest, GetListsRequest, ListPeopleRequest, ObjectChangeRequest,
    PrepareChangeRequest, RenewTokenRequest, StaffApi as _, StaffChangeClass, StaffChangeEffect,
    StaffChangeKind, StaffGroup, StaffSession, op,
};

use crate::flow::{
    CONSOLE, as_module, as_owner, assign, assign_request, content_of, held, newest, open, put_role,
    refused_with, role, role_request, row, sign_at, signed_by, waited,
};
use crate::sessions::{answer, begin, finish};
use crate::world::{Key, PORTAL, Person, World, base64, change, hex, why};

const VIEW: &str = "wallet.staff.view";
const PREPARE: &str = "wallet.settlement.prepare";
const APPROVE: &str = "wallet.settlement.approve";
const HELD: &str = "SELECT count(*) FROM staff.assignment_right WHERE ended_at IS NULL \
                    AND right_name LIKE 'wallet.ops.%'";

/// Signs the person in and checks the rights that the answer shows.
pub(crate) async fn signed_in_with(world: &World, who: &Person, rights: &[&str]) -> StaffSession {
    world.without_computers(1, &[]);
    let begun = begin(world, &Key::new("browser")).await.unwrap();
    let signed = finish(world, answer(&begun, &who.keys[0], PORTAL, 0x05))
        .await
        .unwrap();
    let shown: Vec<&str> = signed.rights.iter().map(Code::as_str).collect();
    assert_eq!(shown, rights);
    signed.session
}

pub(crate) async fn renewed_rights(
    world: &World,
    who: &Person,
    session: &StaffSession,
) -> Vec<Code> {
    let admitted = world.by::<op::RenewToken>(who.id, None);
    let request = RenewTokenRequest {
        session_id: session.id,
    };
    let done = world
        .module
        .renew_token(&mut world.context(), &admitted, request)
        .await;
    done.unwrap().rights
}

// Verifies: STF-020, STF-021, STF-025, STF-033.
// Example: STF-020/a.
#[tokio::test]
async fn a_right_counts_only_after_two_signatures_one_in_the_console_and_the_wait() {
    let (world, a, b) = open().await;
    let c = world.person("c");
    let d = world.member("d");
    let by = (&a, &b);
    put_role(&world, by, role_request("viewer", &[VIEW]))
        .await
        .unwrap();
    assert_eq!(
        world
            .db
            .ask("SELECT count(*) FROM staff.role WHERE code = 'viewer'"),
        "0"
    );
    let asked = put_role(&world, by, role_request("viewer", &[VIEW])).await;
    assert!(asked.unwrap_err().contains("SIGNATURE_NEEDED"));
    let id = newest(&world, "staff.PutRole");
    sign_at(&world, id, (a.id, &a.keys[0], PORTAL))
        .await
        .unwrap();
    sign_at(&world, id, (b.id, &b.keys[0], PORTAL))
        .await
        .unwrap();
    let portal = put_role(&world, by, role_request("viewer", &[VIEW])).await;
    assert!(portal.unwrap_err().contains("SECOND_LOOK_MISSING"));
    sign_at(&world, id, (c.id, &c.keys[0], CONSOLE))
        .await
        .unwrap();
    let early = put_role(&world, by, role_request("viewer", &[VIEW])).await;
    assert!(early.unwrap_err().contains("CHANGE_WAITING"));
    waited(&world);
    put_role(&world, by, role_request("viewer", &[VIEW]))
        .await
        .unwrap();

    assign(&world, by, assign_request(d.id, "viewer"))
        .await
        .unwrap();
    assert!(!held(&world, d.id, VIEW));
    let id = newest(&world, "staff.AssignRole");
    signed_by(&world, id, &a, &b).await;
    waited(&world);
    assert!(!held(&world, d.id, VIEW));
    let given = assigned_now(&world, by, d.id, "viewer").await;
    assert!(held(&world, d.id, VIEW));

    let session = signed_in_with(&world, &d, &[VIEW]).await;

    // The token names the right; only the signed lists count.
    let list = |who: StaffId| {
        let admitted = world.by::<op::ListPeople>(who, None);
        let request = ListPeopleRequest {
            unit: None,
            state: None,
            page_size: None,
            page_token: None,
        };
        let module = world.module.clone();
        let mut context = world.context();
        async move { module.list_people(&mut context, &admitted, request).await }
    };
    list(d.id).await.unwrap();
    let lists = world.by_system::<op::GetLists>();
    let found = world
        .module
        .get_lists(&mut world.context(), &lists, GetListsRequest {})
        .await
        .unwrap();
    let entry = found.assignments.iter().find(|e| e.assignment.id == given);
    let entry = entry.unwrap();
    assert_eq!((entry.signatures.len(), entry.assignment.ended), (2, false));

    // Ending acts at once with one signature, and the list's number rises.
    let end = EndAssignmentRequest {
        assignment_id: given.clone(),
        reason_code: Code::parse("task_ended").unwrap(),
    };
    let admitted = world.by::<op::EndAssignment>(a.id, None);
    change!(world, end_assignment, admitted, end).unwrap();
    assert!(!held(&world, d.id, VIEW));
    assert!(format!("{:?}", list(d.id).await.unwrap_err()).contains("STAFF_RIGHT_MISSING"));
    assert_eq!(
        renewed_rights(&world, &d, &session).await,
        Vec::<Code>::new()
    );
    let after = world
        .module
        .get_lists(&mut world.context(), &lists, GetListsRequest {})
        .await
        .unwrap();
    assert!(after.version > found.version);
}

async fn assigned_now(
    world: &World,
    by: (&Person, &Person),
    person: StaffId,
    code: &str,
) -> kit_contract::UuidText {
    let done = assign(world, by, assign_request(person, code)).await;
    done.unwrap().assignment.id
}

// Verifies: STF-020, STF-026, STF-031.
#[tokio::test]
async fn nobody_gives_a_right_to_the_own_self_or_to_a_second_own_account() {
    let (world, a, b) = open().await;
    let c = world.person("c");
    role(&world, (&a, &b), "viewer", &[VIEW]).await;
    for by in [(&a, &b), (&b, &a)] {
        let own = assign(&world, by, assign_request(a.id, "viewer")).await;
        assert!(own.unwrap_err().contains("OWN_RECORD"));
    }
    // The second account belongs to the same party as the first.
    let second = world.member("second");
    world.arrange(&format!(
        "UPDATE staff.person SET party_id = '00000000-0000-7000-8000-0000000000aa' \
         WHERE id IN ('{}', '{}')",
        row(a.id),
        row(second.id)
    ));
    let own = assign(&world, (&a, &b), assign_request(second.id, "viewer")).await;
    assert!(own.unwrap_err().contains("OWN_RECORD"));
    // Prepared by others, the own account still cannot sign for it.
    assign(&world, (&b, &c), assign_request(second.id, "viewer"))
        .await
        .unwrap();
    let id = newest(&world, "staff.AssignRole");
    sign_at(&world, id, (b.id, &b.keys[0], PORTAL))
        .await
        .unwrap();
    let refused = sign_at(&world, id, (a.id, &a.keys[0], CONSOLE)).await;
    assert!(refused.unwrap_err().contains("OWN_RECORD"));

    let insert = "INSERT INTO staff.assignment_right (assignment_id, person_id, right_name) \
                  SELECT id, person_id, 'wallet.staff.view' FROM staff.assignment LIMIT 1";
    refused_with(as_module(&world, insert), "42501", "assignment_right");
    let given = "UPDATE staff.role SET rights = ARRAY['wallet.ops.bulk']";
    refused_with(as_module(&world, given), "42501", "role");
}

// Verifies: STF-031.
// Example: STF-031/a.
#[tokio::test]
async fn one_person_signs_once_also_with_a_second_key() {
    let (world, a, b) = open().await;
    put_role(&world, (&a, &b), role_request("viewer", &[VIEW]))
        .await
        .unwrap();
    let id = newest(&world, "staff.PutRole");
    let early = sign_at(&world, id, (b.id, &b.keys[0], CONSOLE)).await;
    assert!(early.unwrap_err().contains("SIGNATURE_NEEDED"));
    sign_at(&world, id, (a.id, &a.keys[0], PORTAL))
        .await
        .unwrap();
    let again = sign_at(&world, id, (a.id, &a.keys[1], CONSOLE)).await;
    assert!(again.unwrap_err().contains("SAME_PERSON"));
    let other = sign_at(&world, id, (b.id, &a.keys[0], CONSOLE)).await;
    assert!(other.unwrap_err().contains("KEY_NOT_ACCEPTED"));
    let twice = format!(
        "INSERT INTO staff.signature (change_id, person_id, content_hash, credential_id, origin, \
         nonce, authenticator_data, client_data, signature) SELECT change_id, person_id, \
         content_hash, credential_id, 'console', nonce, authenticator_data, client_data, \
         signature FROM staff.signature WHERE person_id = '{}'",
        row(a.id)
    );
    refused_with(as_module(&world, &twice), "42501", "signature");
    refused_with(
        as_owner(&world, &twice),
        "WC003",
        "this signature does not count: same",
    );
}

// Verifies: STF-031, STF-052.
#[tokio::test]
async fn a_signature_without_a_check_of_the_person_counts_for_nothing() {
    let (world, a, b) = open().await;
    put_role(&world, (&a, &b), role_request("viewer", &[VIEW]))
        .await
        .unwrap();
    let id = newest(&world, "staff.PutRole");
    let nonce = [3_u8; 32];
    let challenge = content_of(&world, id).challenge(&nonce).unwrap();
    let request = staff::SignChangeRequest {
        change_id: id,
        // Present, not verified.
        signature: a.keys[0].sign(challenge.as_bytes(), &nonce, PORTAL, 0x01),
    };
    let admitted = world.by::<op::SignChange>(a.id, None);
    let refused = why(change!(world, sign_change, admitted, request));
    assert!(refused.contains("KEY_NOT_ACCEPTED"), "{refused}");
    assert_eq!(world.db.ask("SELECT count(*) FROM staff.signature"), "0");
}

// Verifies: STF-020, STF-030, PRF-008.
#[tokio::test]
async fn an_approver_who_lost_the_right_in_between_does_not_count() {
    let (world, a, b) = open().await;
    let c = world.person("c");
    let d = world.member("d");
    role(&world, (&a, &b), "viewer", &[VIEW]).await;
    assign(&world, (&a, &b), assign_request(d.id, "viewer"))
        .await
        .unwrap();
    signed_by(&world, newest(&world, "staff.AssignRole"), &a, &c).await;
    waited(&world);
    world.arrange(&format!(
        "UPDATE staff.assignment_right SET ended_at = now() WHERE person_id = '{}'",
        row(c.id)
    ));
    let done = assign(&world, (&a, &b), assign_request(d.id, "viewer")).await;
    assert!(done.unwrap_err().contains("SIGNATURE_NEEDED"));
    assert!(!held(&world, d.id, VIEW));
    let force = "UPDATE staff.change SET state = 'applied' WHERE state = 'approved'";
    refused_with(as_module(&world, force), "42501", "change");
    refused_with(as_owner(&world, force), "WC003", "the change cannot act");
}

// Verifies: STF-022, STF-026.
// Example: STF-022/a.
#[tokio::test]
async fn two_rights_that_may_not_meet_are_refused_also_at_the_same_moment() {
    let (world, a, b) = open().await;
    let d = world.member("d");
    let by = (&a, &b);
    role(&world, by, "maker", &["wallet.ops.adjust.prepare"]).await;
    role(&world, by, "checker", &["wallet.ops.adjust.approve"]).await;
    let guard = world.member_of("g", StaffGroup::Guard);
    let other = assign(&world, by, assign_request(guard.id, "maker")).await;
    assert!(other.unwrap_err().contains("GROUPS_SEPARATED"));
    let admin = world.person("e");
    let money = assign(&world, by, assign_request(admin.id, "maker")).await;
    assert!(money.unwrap_err().contains("RIGHTS_IN_CONFLICT"));
    for code in ["maker", "checker"] {
        assign(&world, by, assign_request(d.id, code))
            .await
            .unwrap();
        signed_by(&world, newest(&world, "staff.AssignRole"), &a, &b).await;
    }
    waited(&world);
    let (first, second) = tokio::join!(
        assign(&world, by, assign_request(d.id, "maker")),
        assign(&world, by, assign_request(d.id, "checker")),
    );
    assert_ne!(first.is_ok(), second.is_ok(), "{first:?} {second:?}");
    let refused = first.err().or(second.err()).unwrap();
    assert!(refused.contains("RIGHTS_IN_CONFLICT"), "{refused}");
    assert_eq!(world.db.ask(HELD), "1");
    let other = if world.db.ask(HELD_CHECKER) == "1" {
        "prepare"
    } else {
        "approve"
    };
    let force = format!(
        "WITH made AS (INSERT INTO staff.assignment (id, person_id, role_code, rights, units, \
         places, from_date, until_date, change_id) VALUES (gen_random_uuid(), '{0}', 'maker', \
         ARRAY['wallet.ops.adjust.{other}'], '{{}}', '{{}}', current_date, current_date + 1, \
         gen_random_uuid()) RETURNING id) INSERT INTO staff.assignment_right (assignment_id, \
         person_id, right_name) SELECT made.id, '{0}', 'wallet.ops.adjust.{other}' FROM made",
        row(d.id)
    );
    refused_with(
        as_owner(&world, &force),
        "WC003",
        "two rights that may not meet",
    );
}

const HELD_CHECKER: &str = "SELECT count(*) FROM staff.assignment_right WHERE ended_at IS NULL \
                            AND right_name = 'wallet.ops.adjust.approve'";

// Verifies: STF-023.
#[tokio::test]
async fn an_assignment_always_has_an_end() {
    let (world, a, b) = open().await;
    let d = world.member("d");
    role(&world, (&a, &b), "viewer", &[VIEW]).await;
    let mut request = assign_request(d.id, "viewer");
    request.until = kit_ids::CalendarDate::parse("2099-01-01").unwrap();
    let long = assign(&world, (&a, &b), request).await;
    assert!(long.unwrap_err().contains("WLT-0002"));
    let endless = format!(
        "INSERT INTO staff.assignment (id, person_id, role_code, rights, units, places, \
         from_date, until_date, change_id) VALUES (gen_random_uuid(), '{}', 'viewer', \
         ARRAY['{VIEW}'], '{{}}', '{{}}', current_date, current_date + 400, gen_random_uuid())",
        row(d.id)
    );
    refused_with(as_owner(&world, &endless), "23514", "assignment");
}

pub(crate) fn prepared(
    by: StaffId,
    content: &[u8],
    class: StaffChangeClass,
) -> PrepareChangeRequest {
    let digest = hex(proofs::Hash::of(content).as_bytes());
    PrepareChangeRequest {
        kind: StaffChangeKind::Batch,
        op: Code::parse("settlement.ApproveBatch").unwrap(),
        r#ref: Code::parse("batch.one").unwrap(),
        digest: Hash::parse(&digest).unwrap(),
        content: base64(content),
        effect: StaffChangeEffect::Neutral,
        change_class: class,
        amount: None,
        to: None,
        prepared_by: by,
        reason: PersonalText::new("the day".to_owned()),
    }
}

/// A preparer and an approver of settlement batches, who are no administrators.
pub(crate) fn settlers(world: &World) -> (Person, Person) {
    let (maker, checker) = (world.member("maker"), world.member("checker"));
    world.grant(maker.id, "maker", &[PREPARE]);
    world.grant(checker.id, "checker", &[APPROVE]);
    (maker, checker)
}

pub(crate) async fn prepare(world: &World, request: PrepareChangeRequest) -> Result<(), String> {
    let admitted = world.by_system::<op::PrepareChange>();
    let done = change!(world, prepare_change, admitted, request);
    done.map(drop).map_err(|failed| format!("{failed:?}"))
}

const STANDING: &str = "SELECT count(*) FROM staff.signature WHERE NOT void";
const STATE: &str = "SELECT state || ':' || class FROM staff.change WHERE ref = 'batch.one'";

// Verifies: STF-030, STF-032, STF-035.
// Example: STF-032/a.
#[tokio::test]
async fn a_changed_content_loses_its_signatures() {
    let (world, ..) = open().await;
    let (maker, checker) = settlers(&world);
    prepare(&world, prepared(maker.id, b"one", StaffChangeClass::S2))
        .await
        .unwrap();
    let id = newest(&world, "settlement.ApproveBatch");
    signed_by(&world, id, &maker, &checker).await;
    assert_eq!(world.db.ask(STATE), "approved:2");
    let old = content_of(&world, id);
    prepare(&world, prepared(maker.id, b"two", StaffChangeClass::S2))
        .await
        .unwrap();
    assert_eq!(world.db.ask(STATE), "waiting:2");
    assert_eq!(world.db.ask(STANDING), "0");
    let request = staff::SignChangeRequest {
        change_id: id,
        signature: maker.keys[0].approve(&old),
    };
    let admitted = world.by::<op::SignChange>(maker.id, None);
    let stale = why(change!(world, sign_change, admitted, request));
    assert!(stale.contains("CHANGE_DIFFERS"), "{stale}");
    let back = "UPDATE staff.signature SET void = false";
    refused_with(
        as_owner(&world, back),
        "WC003",
        "a signature only becomes void",
    );
    let mut wrong = prepared(maker.id, b"three", StaffChangeClass::S2);
    wrong.content = base64(b"other");
    assert!(
        prepare(&world, wrong)
            .await
            .unwrap_err()
            .contains("CHANGE_DIFFERS")
    );
    let mut unlisted = prepared(maker.id, b"one", StaffChangeClass::S1);
    unlisted.op = Code::parse("settlement.Invented").unwrap();
    assert!(
        prepare(&world, unlisted)
            .await
            .unwrap_err()
            .contains("STAFF_RIGHT_MISSING")
    );
    let mut own = prepared(maker.id, b"one", StaffChangeClass::S1);
    own.op = Code::parse("staff.AssignRole").unwrap();
    assert!(
        prepare(&world, own)
            .await
            .unwrap_err()
            .contains("STAFF_RIGHT_MISSING")
    );
    let link = prepared(maker.id, b"four", StaffChangeClass::S1);
    let link = PrepareChangeRequest {
        r#ref: Code::parse("https://sign.example").unwrap(),
        ..link
    };
    assert!(
        prepare(&world, link)
            .await
            .unwrap_err()
            .contains("WLT-0002")
    );
}

pub(crate) async fn object(
    world: &World,
    id: kit_ids::StaffChangeId,
    who: StaffId,
) -> Result<staff::ObjectChangeResponse, crate::world::Failed> {
    let admitted = world.by::<op::ObjectChange>(who, None);
    change!(
        world,
        object_change,
        admitted,
        ObjectChangeRequest { change_id: id }
    )
}

// Verifies: STF-034, STF-035, STF-036, STF-038.
// Example: STF-034/a.
#[tokio::test]
async fn a_loosening_change_waits_in_sight_and_one_objection_ends_it() {
    let (world, a, b) = open().await;
    let d = world.member("d");
    role(&world, (&a, &b), "viewer", &[VIEW]).await;
    assign(&world, (&a, &b), assign_request(d.id, "viewer"))
        .await
        .unwrap();
    let id = newest(&world, "staff.AssignRole");
    sign_at(&world, id, (a.id, &a.keys[0], PORTAL))
        .await
        .unwrap();
    world.unwatched(true);
    let waits = sign_at(&world, id, (b.id, &b.keys[0], CONSOLE)).await;
    assert!(waits.unwrap_err().contains("CHANGE_WAITING"));
    world.unwatched(false);
    sign_at(&world, id, (b.id, &b.keys[0], CONSOLE))
        .await
        .unwrap();
    let soon = "UPDATE staff.change SET acts_at = now() WHERE state = 'approved'";
    refused_with(
        as_owner(&world, soon),
        "WC003",
        "the waiting time does not change",
    );

    let safety = world.member_of("s", StaffGroup::Safety);
    assert!(why(object(&world, id, d.id).await).contains("STAFF_RIGHT_MISSING"));
    object(&world, id, safety.id).await.unwrap();
    waited(&world);
    let done = assign(&world, (&a, &b), assign_request(d.id, "viewer")).await;
    // The objected change is over: asking again only proposes a new one without signatures.
    assert!(done.is_ok());
    assert!(!held(&world, d.id, VIEW));
    let again = "UPDATE staff.change SET state = 'waiting', approved_at = NULL, acts_at = NULL \
                 WHERE state = 'objected'";
    refused_with(
        as_owner(&world, again),
        "WC003",
        "the change cannot change so",
    );
}

// Verifies: STF-036.
#[tokio::test]
async fn a_change_expires_and_is_signed_no_more() {
    let (world, ..) = open().await;
    let (maker, checker) = settlers(&world);
    prepare(&world, prepared(maker.id, b"one", StaffChangeClass::S2))
        .await
        .unwrap();
    let id = newest(&world, "settlement.ApproveBatch");
    sign_at(&world, id, (maker.id, &maker.keys[0], PORTAL))
        .await
        .unwrap();
    world.arrange(
        "ALTER TABLE staff.change DISABLE TRIGGER guard_change; \
         UPDATE staff.change SET prepared_at = now() - interval '73 hours', \
             expires_at = now() - interval '1 hour'; \
         ALTER TABLE staff.change ENABLE ALWAYS TRIGGER guard_change",
    );
    let late = sign_at(&world, id, (checker.id, &checker.keys[0], PORTAL)).await;
    assert!(late.unwrap_err().contains("CHANGE_OVER"));
    let mut context = world.context();
    world.module.follow_time(&mut context).await.unwrap();
    assert_eq!(world.db.ask(STATE), "expired:2");
}

/// Makes the person also a customer with this party.
pub(crate) fn customer(world: &World, person: StaffId, party: kit_ids::PartyId) {
    world.arrange(&format!(
        "UPDATE staff.person SET party_id = '{}' WHERE id = '{}'",
        crate::world::uuid(u128::from_be_bytes(party.to_bytes())),
        row(person)
    ));
}

pub(crate) async fn seen(world: &World, who: StaffId) -> usize {
    use staff::StaffApi as _;
    let request = staff::ListChangesRequest {
        state: None,
        kind: None,
        page_size: None,
        page_token: None,
    };
    let admitted = world.by::<op::ListChanges>(who, None);
    let module = std::sync::Arc::new(world.module.clone());
    let mut context = world.context();
    let listed = module.list_changes(&mut context, &admitted, request).await;
    listed.unwrap().changes.len()
}

// Verifies: STF-015.
#[tokio::test]
async fn nobody_opens_changes_or_approves_what_names_the_own_customer_record() {
    let (world, ..) = open().await;
    let (maker, checker) = settlers(&world);
    let party = kit_ids::PartyId::new(&*world.clock, &kit_ids::SeededRandom::new(5));
    customer(&world, checker.id, party);
    let about = |reference: &str, to: Option<&str>| PrepareChangeRequest {
        r#ref: Code::parse(reference).unwrap(),
        to: to.map(|to| kit_contract::EntityRef::parse(to).unwrap()),
        amount: to.map(|_| {
            let currency = kit_money::Currency::parse("USD").unwrap();
            kit_money::Money::new(currency, 100)
        }),
        ..prepared(maker.id, b"one", StaffChangeClass::S2)
    };
    let own = party.to_string();
    let requests = [
        about(&format!("{own}:3"), None),
        about("batch.two", Some(&own)),
    ];
    // Withdrawn changes stay listed for those who are not concerned.
    for (listed, request) in (1..).zip(requests) {
        prepare(&world, request).await.unwrap();
        let id = newest(&world, "settlement.ApproveBatch");
        sign_at(&world, id, (maker.id, &maker.keys[0], PORTAL))
            .await
            .unwrap();
        let approved = sign_at(&world, id, (checker.id, &checker.keys[0], CONSOLE)).await;
        assert!(approved.unwrap_err().contains("OWN_RECORD"));
        let objected = why(object(&world, id, checker.id).await);
        assert!(objected.contains("OWN_RECORD"), "{objected}");
        assert_eq!(seen(&world, checker.id).await, 0);
        assert_eq!(seen(&world, maker.id).await, listed);
        let forged = format!(
            "INSERT INTO staff.signature (change_id, person_id, content_hash, credential_id, \
             origin, nonce, authenticator_data, client_data, signature) SELECT c.id, k.person_id, \
             sha256(c.signed_content), k.id, 'console', '\\x01', '\\x01', '\\x01', '\\x01' \
             FROM staff.change AS c, staff.credential AS k WHERE k.person_id = '{}' AND c.state = 'waiting' LIMIT 1",
            row(checker.id)
        );
        refused_with(as_owner(&world, &forged), "WC003", "does not count: own");
        world.arrange("UPDATE staff.change SET state = 'withdrawn' WHERE state = 'waiting'");
    }
    // The person cannot open such a change either.
    customer(&world, maker.id, party);
    let refused = prepare(&world, about(&format!("{own}:4"), None)).await;
    assert!(refused.unwrap_err().contains("OWN_RECORD"));
}

// Verifies: STF-037.
#[tokio::test]
async fn a_list_and_a_notice_carry_no_link_and_no_words_of_the_preparer() {
    let (world, ..) = open().await;
    let (maker, checker) = settlers(&world);
    for link in ["www.sign.example", "a/sign"] {
        let request = PrepareChangeRequest {
            r#ref: Code::parse(link).unwrap(),
            ..prepared(maker.id, b"one", StaffChangeClass::S1)
        };
        let refused = prepare(&world, request).await.unwrap_err();
        assert!(refused.contains("WLT-0002"), "{link}: {refused}");
    }
    let urging = "URGENT sign now at https://sign.example";
    let request = PrepareChangeRequest {
        reason: PersonalText::new(urging.to_owned()),
        ..prepared(maker.id, b"one", StaffChangeClass::S2)
    };
    prepare(&world, request).await.unwrap();
    assert_eq!(seen(&world, checker.id).await, 1);
    // Neither a notice nor the stored change holds the words in clear.
    let clear = "SELECT (SELECT count(*) FROM staff.kit_outbox AS o \
                 WHERE position('URGENT' IN o::text) > 0) + (SELECT count(*) FROM staff.change \
                 AS c WHERE position('URGENT' IN c::text) > 0 OR position(convert_to('URGENT', \
                 'UTF8') IN c.content || c.signed_content) > 0)";
    assert_eq!(world.db.ask(clear), "0");
    let link = "UPDATE staff.change SET state = 'withdrawn' WHERE state = 'waiting'; \
                INSERT INTO staff.change (id, module, kind, op, ref, digest, content, \
                signed_content, effect, class, prepared_by, prepared_at, reason_sealed, \
                party_ids, expires_at, state) SELECT gen_random_uuid(), module, kind, op, \
                'www.sign.example', digest, content, signed_content, effect, class, prepared_by, \
                prepared_at, reason_sealed, party_ids, expires_at, 'waiting' FROM staff.change";
    refused_with(as_owner(&world, link), "23514", "change");
}
