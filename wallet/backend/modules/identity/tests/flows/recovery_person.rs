// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Who confirms that a person is present: staff and agents, the code the person shows, and
//! children with a guardian.

use identity::{AddProofRequest, ConfirmPersonRequest, ConfirmPersonResponse, ExpectPersonRequest};
use identity::{IdentityConfirmerState, IdentityError as E, IdentityPerson, IdentityProof};
use identity::{IdentityProofKind, IdentityProofRequest, IdentityProofSource};
use identity::{IdentityRecoveryCase as Case, IdentityRecoveryState as State, SetConfirmerRequest};
use identity::{Settings, op};
use kit_contract::testing::{OTHER_STAFF, STAFF, admitted};
use kit_contract::{ActingFor, Admitted, Approved, Call, Caller, Code, EntityRef, Halt};
use kit_contract::{PersonalText, Principal, Session, Strength, Token, UuidText};
use kit_errors::GeneralError;
use kit_ids::{ApprovalId, OutletId, PartyId, SessionId};

use crate::newphone::{NUMBER, add_proof, face, register, start_by_number};
use crate::phone::{Phone, begin, row_id, trusted};
use crate::recovery::{attempt, by_person, by_staff, look, refuses, staff_two, stop};
use crate::recovery_pin::{PinDouble, Recovering, recovering};
use crate::sessions::sign_in;
use crate::world::{CELL, PARTY, PhoneKey, World, public};

pub(crate) const OTHER: &str = "pty_01jv000000e00800000000000b";
const OUTLET: &str = "agt_01jv000000e00800000000000g";
const ELSEWHERE: &str = "agt_01jv000000e00800000000000h";

pub(crate) async fn shown_code(world: &World<PinDouble>, session: SessionId) -> Token {
    let request = AddProofRequest {
        session_id: session,
        proof: IdentityProof::Request(IdentityProofRequest {
            source: IdentityProofSource::InPerson,
        }),
    };
    let admitted = public::<op::AddProof>();
    let mut context = world.context();
    let done = world
        .sign_in
        .add_proof(&mut context, &admitted, request)
        .await
        .unwrap();
    done.progress.person_code.unwrap().digits
}

async fn confirm(
    world: &World<PinDouble>,
    admitted: &Admitted<op::ConfirmPerson>,
    person: IdentityPerson,
) -> Result<ConfirmPersonResponse, Halt<E>> {
    let request = ConfirmPersonRequest {
        person,
        document_kind: Code::parse("passport").unwrap(),
    };
    let mut context = world.context();
    world
        .sign_in
        .confirm_person(&mut context, admitted, request)
        .await
}

pub(crate) async fn confirm_code(
    world: &World<PinDouble>,
    code: &Token,
) -> Result<ConfirmPersonResponse, Halt<E>> {
    let staff = staff_two(STAFF, OTHER_STAFF);
    confirm(world, &staff, IdentityPerson::Code(code.clone())).await
}

pub(crate) async fn confirm_phone(
    world: &World<PinDouble>,
    number: &str,
) -> Result<ConfirmPersonResponse, Halt<E>> {
    let staff = staff_two(STAFF, OTHER_STAFF);
    let person = IdentityPerson::Phone(PersonalText::new(number.to_owned()));
    confirm(world, &staff, person).await
}

/// A recovery of a lost phone, started on a new one.
async fn on_new_phone(world: &World<PinDouble>) -> (ApprovalId, SessionId) {
    let (session, _) = start_by_number(world, NUMBER).await;
    let keys = Phone {
        phone_key: PhoneKey::new(),
        approval_key: PhoneKey::new(),
    };
    register(world, session, &keys).await.unwrap();
    let found = by_person(world, Case::LostPhone, session).await.unwrap();
    (found.approval_id, session)
}

fn confirmations(world: &World<PinDouble>) -> String {
    world
        .db
        .ask("SELECT count(*) FROM identity.recovery_confirmation")
}

// Verifies: IDN-106, IDN-121.
#[tokio::test(flavor = "multi_thread")]
async fn a_shown_code_counts_once_and_only_for_a_named_person() {
    let Recovering { world, .. } = recovering(Settings::default()).await;
    let _phone = trusted(&world);
    let (id, session) = on_new_phone(&world).await;
    let code = shown_code(&world, session).await;
    // Before a face check the recovery names nobody, and nobody can be confirmed.
    let unnamed = confirm_code(&world, &code).await;
    assert!(
        matches!(unnamed, Err(Halt::Module(E::MoreProofNeeded { .. }))),
        "{unnamed:?}"
    );
    add_proof(&world, session, face()).await.unwrap();
    let wrong = confirm_code(&world, &Token::parse("0000000000").unwrap()).await;
    assert!(
        matches!(wrong, Err(Halt::Module(E::PersonCodeInvalid))),
        "{wrong:?}"
    );
    let done = confirm_code(&world, &code).await.unwrap();
    assert_eq!(done.proof, IdentityProofKind::Branch);
    let again = confirm_code(&world, &code).await.unwrap();
    assert_eq!((again.approval_id, again.expires_at), (id, done.expires_at));
    let other = staff_two(OTHER_STAFF, STAFF);
    let used = confirm(&world, &other, IdentityPerson::Code(code)).await;
    assert!(
        matches!(used, Err(Halt::Module(E::PersonCodeInvalid))),
        "{used:?}"
    );
    assert_eq!(confirmations(&world), "1");
    // The number alone never reaches a recovery that brings a new phone.
    let by_number = confirm(
        &world,
        &other,
        IdentityPerson::Phone(PersonalText::new(NUMBER.to_owned())),
    )
    .await;
    assert!(
        matches!(by_number, Err(Halt::Module(E::PersonCodeInvalid))),
        "{by_number:?}"
    );
}

// Verifies: IDN-106.
#[tokio::test(flavor = "multi_thread")]
async fn a_late_code_is_refused_and_a_used_one_stays_used() {
    let short = Settings {
        confirmation_seconds: 1,
        ..Settings::default()
    };
    let Recovering { world, .. } = recovering(short).await;
    let _phone = trusted(&world);
    let (_, session) = on_new_phone(&world).await;
    add_proof(&world, session, face()).await.unwrap();
    let code = shown_code(&world, session).await;
    tokio::time::sleep(core::time::Duration::from_millis(1100)).await;
    let late = confirm_code(&world, &code).await;
    assert!(
        matches!(late, Err(Halt::Module(E::PersonCodeInvalid))),
        "{late:?}"
    );
    assert_eq!(confirmations(&world), "0");
    let used = "UPDATE identity.person_code SET used_at = now()";
    refuses(&world, used, "WC003: the code is used up");
    let longer = "UPDATE identity.person_code SET expires_at = made_at + interval '1 hour'";
    refuses(&world, longer, "WC003: the code is used up");
}

// Verifies: IDN-106.
#[tokio::test(flavor = "multi_thread")]
async fn a_registered_phone_names_its_owner_for_the_code() {
    let Recovering { world, .. } = recovering(Settings::default()).await;
    let _phone = trusted(&world);
    let (session, _) = begin(&world).await;
    let found = by_person(&world, Case::ForgottenPin, session)
        .await
        .unwrap();
    let code = shown_code(&world, session).await;
    confirm_code(&world, &code).await.unwrap();
    assert_eq!(look(&world, found.approval_id).await.state, State::Ready);
}

// Verifies: IDN-106, IDN-100.
#[tokio::test(flavor = "multi_thread")]
async fn the_own_number_counts_only_for_a_person_without_the_app() {
    let Recovering { world, .. } = recovering(Settings::default()).await;
    let access = format!(
        "INSERT INTO identity.access (party_id) VALUES ('{}')",
        row_id(PARTY)
    );
    attempt(&world, &access).unwrap();
    let id = by_staff(&world, Case::ForgottenPin)
        .await
        .unwrap()
        .approval_id;
    let done = confirm_phone(&world, NUMBER).await.unwrap();
    assert_eq!(
        (done.approval_id, done.proof),
        (id, IdentityProofKind::Branch)
    );
    assert_eq!(look(&world, id).await.state, State::Ready);

    let Recovering { world, .. } = recovering(Settings::default()).await;
    let _phone = trusted(&world);
    by_staff(&world, Case::ForgottenPin).await.unwrap();
    let app = confirm_phone(&world, NUMBER).await;
    assert!(
        matches!(app, Err(Halt::Module(E::PersonCodeInvalid))),
        "{app:?}"
    );
    assert_eq!(confirmations(&world), "0");
}

/// A second person with open access, and `party` naming that person for the number.
fn another_person(world: &World<PinDouble>) {
    let insert = format!(
        "INSERT INTO identity.access (party_id) VALUES ('{}')",
        row_id(OTHER)
    );
    attempt(world, &insert).unwrap();
    OTHER.clone_into(&mut world.answers.person.lock().unwrap());
}

/// An agent: a signed-in person who approves and acts for an outlet.
fn agent(session: SessionId, phone: &PhoneKey, outlet: &str) -> Admitted<op::ConfirmPerson> {
    let cell = kit_ids::CellId::parse(CELL).unwrap();
    let party = PartyId::parse(PARTY).unwrap();
    let token = Session::proven(session, party, crate::sessions::thumb(phone));
    let approval = ApprovalId::parse("apr_01jv000000e00800000000000f").unwrap();
    let act = Code::parse("change:identity_person:code").unwrap();
    let content = crate::sessions::thumb(phone);
    let approved = Approved::proven(approval, Strength::Approve, act, content);
    let channel = kit_contract::Channel::App;
    let principal = Principal::person(cell, channel, Caller::Agent, token, Some(approved)).unwrap();
    let right = Code::parse("wallet.identity.confirm_person").unwrap();
    let outlet = EntityRef::parse(outlet).unwrap();
    let principal = principal.acting(ActingFor::proven(outlet, [right]));
    let until = crate::sessions::later(kit_ids::Clock::now(&kit_ids::SystemClock), 30);
    let key = UuidText::parse("01890000-0000-7000-8000-000000000003").unwrap();
    Admitted::check(&Call::new(principal, until).with_key(key)).unwrap()
}

async fn enter(world: &World<PinDouble>, state: IdentityConfirmerState) {
    let request = SetConfirmerRequest {
        party_id: PartyId::parse(PARTY).unwrap(),
        outlet_id: OutletId::parse(OUTLET).unwrap(),
        state,
    };
    let admitted = staff_two::<op::SetConfirmer>(STAFF, OTHER_STAFF);
    let mut context = world.context();
    let done = world
        .sign_in
        .set_confirmer(&mut context, &admitted, request)
        .await
        .unwrap();
    assert_eq!(done.confirmer.state, state);
}

fn agents(limit: u8) -> Settings {
    Settings {
        agents_confirm: true,
        agent_confirmations_a_day: limit,
        ..Settings::default()
    }
}

fn not_allowed(answer: &Result<ConfirmPersonResponse, Halt<E>>) {
    let code = GeneralError::NotAllowed;
    let expected: Halt<E> = code.into();
    assert_eq!(
        format!("{:?}", answer.as_ref().err()),
        format!("{:?}", Some(&expected))
    );
}

/// An agent with a session and a second person with a recovery that names them.
async fn counter(
    settings: Settings,
) -> (
    World<PinDouble>,
    Admitted<op::ConfirmPerson>,
    Admitted<op::ConfirmPerson>,
    Token,
) {
    let Recovering { world, .. } = recovering(settings).await;
    let phone = trusted(&world);
    let session = sign_in(&world, &phone).await;
    *world.answers.evidence.lock().unwrap() = Some(b"agent-approval".to_vec());
    let admitted = agent(session, &phone.phone_key, OUTLET);
    let away = agent(session, &phone.phone_key, ELSEWHERE);
    another_person(&world);
    let (_, own) = on_new_phone(&world).await;
    add_proof(&world, own, face()).await.unwrap();
    let code = shown_code(&world, own).await;
    (world, admitted, away, code)
}

// Verifies: IDN-106, IDN-104.
#[tokio::test(flavor = "multi_thread")]
async fn only_a_listed_agent_of_that_outlet_confirms_and_never_twice() {
    let (world, admitted, away, code) = counter(agents(5)).await;
    let shown = IdentityPerson::Code(code.clone());
    not_allowed(&confirm(&world, &admitted, shown.clone()).await);
    enter(&world, IdentityConfirmerState::Active).await;
    not_allowed(&confirm(&world, &away, shown.clone()).await);
    let done = confirm(&world, &admitted, shown.clone()).await.unwrap();
    assert_eq!(done.proof, IdentityProofKind::Agent);
    // A second recovery of the same person is not for the same agent.
    let first = done.approval_id;
    stop(&world, &public::<op::StopRecovery>(), first)
        .await
        .unwrap();
    let (_, next) = on_new_phone(&world).await;
    add_proof(&world, next, face()).await.unwrap();
    let code = shown_code(&world, next).await;
    let twice = confirm(&world, &admitted, IdentityPerson::Code(code.clone())).await;
    assert!(
        matches!(twice, Err(Halt::Module(E::SamePerson))),
        "{twice:?}"
    );
    enter(&world, IdentityConfirmerState::Ended).await;
    not_allowed(&confirm(&world, &admitted, IdentityPerson::Code(code)).await);
    assert_eq!(confirmations(&world), "1");
}

// Verifies: IDN-106.
// Example: IDN-106/a.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_is_bound_by_the_setting_the_number_of_a_day_and_the_own_person() {
    let (world, admitted, _, code) = counter(Settings::default()).await;
    enter(&world, IdentityConfirmerState::Active).await;
    not_allowed(&confirm(&world, &admitted, IdentityPerson::Code(code)).await);

    let (world, admitted, _, code) = counter(agents(0)).await;
    enter(&world, IdentityConfirmerState::Active).await;
    let full = confirm(&world, &admitted, IdentityPerson::Code(code)).await;
    let limited = format!("{full:?}").contains("TOO_MANY_REQUESTS");
    assert!(limited, "{full:?}");
    assert_eq!(confirmations(&world), "0");

    // The person who asks is the agent.
    let Recovering { world, .. } = recovering(agents(5)).await;
    let phone = trusted(&world);
    let session = sign_in(&world, &phone).await;
    *world.answers.evidence.lock().unwrap() = Some(b"agent-approval".to_vec());
    let admitted = agent(session, &phone.phone_key, OUTLET);
    let (_, own) = on_new_phone(&world).await;
    add_proof(&world, own, face()).await.unwrap();
    let code = shown_code(&world, own).await;
    enter(&world, IdentityConfirmerState::Active).await;
    let own = confirm(&world, &admitted, IdentityPerson::Code(code.clone())).await;
    assert!(matches!(own, Err(Halt::Module(E::SamePerson))), "{own:?}");
}

// Verifies: IDN-106.
#[tokio::test(flavor = "multi_thread")]
async fn the_database_takes_no_confirmation_that_breaks_a_rule() {
    let Recovering { world, .. } = recovering(agents(5)).await;
    let _phone = trusted(&world);
    let id = by_staff(&world, Case::ForgottenPin)
        .await
        .unwrap()
        .approval_id;
    let id = row_id(&id.to_string());
    let agent_row = format!(
        "INSERT INTO identity.recovery_confirmation (recovery_id, kind, confirmer, outlet,
         document_kind, evidence, expires_at) VALUES ('{id}', 'agent', gen_random_uuid(),
         gen_random_uuid(), 'passport', 'x', now() + interval '30 minutes')"
    );
    refuses(&world, &agent_row, "WC003: not a confirmer");
    let one_person = format!(
        "INSERT INTO identity.recovery_confirmation (recovery_id, kind, confirmer, second,
         document_kind, expires_at) VALUES ('{id}', 'branch', '{id}', '{id}', 'passport',
         now() + interval '30 minutes')"
    );
    refuses(&world, &one_person, "23514");
    let long = format!(
        "INSERT INTO identity.recovery_confirmation (recovery_id, kind, confirmer, second,
         document_kind, expires_at) VALUES ('{id}', 'branch', gen_random_uuid(),
         gen_random_uuid(), 'passport', now() + interval '3 hours')"
    );
    refuses(&world, &long, "23514");
    let party = row_id(PARTY);
    let listed = format!(
        "INSERT INTO identity.confirmer (party_id, outlet_id, state, changed_by, second)
         VALUES ('{party}', '{id}', 'active', gen_random_uuid(), gen_random_uuid())"
    );
    attempt(&world, &listed).unwrap();
    let own = agent_row
        .replacen("gen_random_uuid()", &format!("'{party}'"), 1)
        .replacen("gen_random_uuid()", &format!("'{id}'"), 1);
    refuses(&world, &own, "WC003: nobody confirms the own person");
}

async fn expect(world: &World<PinDouble>, person: &str, guardian: &str) -> Result<(), Halt<E>> {
    let request = ExpectPersonRequest {
        party_id: PartyId::parse(person).unwrap(),
        guardian_id: Some(PartyId::parse(guardian).unwrap()),
    };
    let admitted = admitted::<op::ExpectPerson>(Caller::System).unwrap();
    let mut context = world.context();
    let done = world
        .sign_in
        .expect_person(&mut context, &admitted, request)
        .await;
    done.map(drop)
}

// Verifies: IDN-130.
#[tokio::test(flavor = "multi_thread")]
async fn a_child_with_a_guardian_is_refused_until_the_guardian_can_confirm() {
    let Recovering { world, told } = recovering(Settings::default()).await;
    let _phone = trusted(&world);
    assert!(expect(&world, PARTY, PARTY).await.is_err());
    expect(&world, PARTY, OTHER).await.unwrap();
    expect(&world, PARTY, OTHER).await.unwrap();
    let third = "pty_01jv000000e00800000000000c";
    assert!(expect(&world, PARTY, third).await.is_err());
    assert_eq!(told.expected.lock().unwrap().len(), 2);
    let by_staff = by_staff(&world, Case::ForgottenPin).await;
    assert!(
        matches!(by_staff, Err(Halt::Module(E::GuardianNeeded))),
        "{by_staff:?}"
    );
    let (id, session) = on_new_phone(&world).await;
    let by_face = add_proof(&world, session, face()).await;
    assert!(
        matches!(by_face, Err(Halt::Module(E::GuardianNeeded))),
        "{by_face:?}"
    );
    assert_eq!(look(&world, id).await.state, State::Proving);
    let (party, device) = (row_id(PARTY), "01900000-0000-7000-8000-0000000000d3");
    let registered =
        format!("INSERT INTO identity.device (id, party_id) VALUES ('{device}', '{party}')");
    attempt(&world, &registered).unwrap();
    let key = PhoneKey::new();
    let keyed = format!(
        "INSERT INTO identity.device_key (thumbprint, public_key, kind, device_id, party_id,
         hardware_proof, enrolment) VALUES ('{}', decode('{}', 'hex'), 'phone', '{device}',
         '{party}', 'proof', 'enrolment')",
        key.thumbprint(),
        crate::world::hex(&key.public())
    );
    attempt(&world, &keyed).unwrap();
    let trust = format!(
        "UPDATE identity.device SET state = 'trusted', trusted_at = now(),
         trust_basis = '{{branch,pin}}' WHERE id = '{device}'"
    );
    refuses(&world, &trust, "WC003: a guardian must confirm");
}
