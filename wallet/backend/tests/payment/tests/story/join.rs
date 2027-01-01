// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A new customer through the operations of the modules: onboarding, sign-in and a wallet.

use identity::{
    AddProofRequest, CompleteSignInRequest, IdentityFaceCheck, IdentityProof, IdentitySignInStart,
    RegisterDeviceRequest, SendCodeRequest, StartSignInRequest, op as sign,
};
use kit_class::Purpose;
use kit_contract::testing::{Ask, admitted};
use kit_contract::{Admitted, Caller, Declared, EntityRef, Module, Reading, Token, Value, Wire};
use kit_db::{Cause, DbError};
use kit_ids::{DeviceId, PartyId, SessionId, WalletId};
use parties::{PartyApi, PartyNameScript, PartyState};
use payment::text::decode;
use proofs::PinPurpose;
use wallets::{
    Evidence, Opening, Proposed, WalletHolderRight, WalletKind, WalletPurpose, WalletSigning,
};

use crate::phone::{Key, b64, envelope, first_pin, sealed};
use crate::world::{World, code, etb, hex};

fn request<R: Wire>(members: impl IntoIterator<Item = (&'static str, Value)>) -> R {
    R::decode(Value::from_iter(members), Reading::REQUEST).unwrap()
}

macro_rules! party {
    ($world:expr, $method:ident, $op:ident, $body:expr) => {{
        let asked = admitted::<parties::op::$op>(Caller::System).unwrap();
        let body = $body;
        $world
            .context(&$world.people_db, "onboarding")
            .transaction(Cause::operation("party.Test"), async |tx| {
                let answer = $world
                    .parties
                    .$method(tx, &asked, request(body.clone()))
                    .await;
                Ok::<_, DbError>(answer.unwrap())
            })
            .await
            .unwrap()
    }};
}

/// The person as onboarding leaves them: a party with a number and open access.
pub(crate) async fn onboard(world: &World, given: &str, number: &str) -> PartyId {
    onboard_as(world, given, number, None).await
}

/// The same with a second name in the writing of the person.
pub(crate) async fn onboard_as(
    world: &World,
    given: &str,
    number: &str,
    local: Option<&str>,
) -> PartyId {
    let name = Value::from_iter([
        ("script", "PARTY_NAME_SCRIPT_LATIN"),
        ("given", given),
        ("family", "Customer"),
    ]);
    let local = local
        .map(|given| Value::from_iter([("script", "PARTY_NAME_SCRIPT_LOCAL"), ("given", given)]));
    let names: Vec<Value> = [name].into_iter().chain(local).collect();
    let made = party!(
        world,
        create,
        Create,
        [
            ("kind", Value::from("PARTY_KIND_PERSON")),
            ("dateOfBirth", Value::from("1990-04-02")),
            ("names", Value::from(names.clone())),
        ]
    );
    let party = made.party_id;
    let set = party!(
        world,
        set_status,
        SetStatus,
        [
            ("partyId", Value::from(party.to_string())),
            ("state", Value::from("PARTY_STATE_ACTIVE")),
            ("reasonCode", Value::from("done")),
            ("source", Value::from("PARTY_RESTRICTION_SOURCE_RISK")),
        ]
    );
    assert_eq!(set.state, PartyState::Active);
    party!(
        world,
        add_contact,
        AddContact,
        [
            ("partyId", Value::from(party.to_string())),
            ("type", Value::from("PARTY_CONTACT_TYPE_PHONE")),
            ("value", Value::from(number)),
            ("method", Value::from("PARTY_CONTACT_METHOD_OTP")),
            ("primary", Value::from(true)),
        ]
    );
    let level = party!(
        world,
        set_level,
        SetLevel,
        [
            ("partyId", Value::from(party.to_string())),
            ("level", Value::from("PARTY_LEVEL_LEVEL2")),
            ("reasonCode", Value::from("done")),
        ]
    );
    assert_eq!(level.party_id, party);
    // No operation opens access yet; written as the module would leave it.
    let cause = "SELECT kit.open_cause('test', sha256('a'), 'identity.StartSignIn', \
        '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
    let insert = format!(
        "INSERT INTO identity.access (party_id) VALUES ('{}')",
        hex(&party.to_bytes())
    );
    let role = "SET LOCAL ROLE identity_write";
    world
        .db
        .psql("identity", &["BEGIN", cause, role, &insert, "COMMIT"])
        .unwrap();
    party
}

pub(crate) struct Joined {
    pub(crate) device: DeviceId,
    pub(crate) session: SessionId,
}

/// Sign-in on a new phone: the number, the phone, the first PIN, the code, the face, the PIN.
pub(crate) async fn sign_in(
    world: &World,
    party: PartyId,
    (number, pin): (&str, &str),
    (phone_key, approval_key): (&Key, &Key),
) -> Joined {
    let start = StartSignInRequest {
        start: IdentitySignInStart::Phone(World::personal(number)),
    };
    let asked = admitted::<sign::StartSignIn>(Caller::Public).unwrap();
    let started = world
        .context(&world.identity_db, "identity")
        .transaction(Cause::operation("identity.StartSignIn"), async |tx| {
            let answer = world
                .identity
                .start_sign_in(tx, &asked, start.clone())
                .await;
            Ok::<_, DbError>(answer.unwrap())
        })
        .await
        .unwrap();
    let session = started.session_id;
    let mut ctx = world.context(&world.identity_db, "identity");
    let register = RegisterDeviceRequest {
        session_id: session,
        phone_key: b64(&phone_key.public()),
        phone_key_proof: b64(b"hardware"),
        approval_key: Some(b64(&approval_key.public())),
        name: World::personal("My phone"),
        model: World::personal("Model 2"),
        system: World::personal("System 15"),
        first_entry_hash: None,
    };
    let asked = admitted::<sign::RegisterDevice>(Caller::Public).unwrap();
    let registered = world
        .identity
        .register_device(&mut ctx, &asked, register)
        .await
        .unwrap();
    let device = registered.device_id;
    first_pin(world, (party, device), phone_key, (session, pin)).await;
    let asked = admitted::<sign::SendCode>(Caller::Public).unwrap();
    let asking = SendCodeRequest {
        purpose: identity::IdentityCodePurpose::SignIn,
        session_id: Some(session),
        new_phone: None,
    };
    world
        .identity
        .send_code(&mut ctx, &asked, asking)
        .await
        .unwrap();
    let sent = world.sent.lock().unwrap().last().unwrap().clone();
    let content = decode(registered.content.as_str()).unwrap();
    let check = format!("check-{}", world.next());
    let face = (party, content.clone());
    world.faces.lock().unwrap().insert(check.clone(), face);
    let asked = admitted::<sign::AddProof>(Caller::Public).unwrap();
    for proof in [
        IdentityProof::SmsCode(Token::parse(&sent).unwrap()),
        IdentityProof::Face(IdentityFaceCheck {
            check_ref: Token::parse(&check).unwrap(),
        }),
    ] {
        let request = AddProofRequest {
            session_id: session,
            proof,
        };
        world
            .identity
            .add_proof(&mut ctx, &asked, request)
            .await
            .unwrap();
    }
    let asked_for = (content.as_slice(), PinPurpose::Approve);
    let envelope = envelope(world, (party, phone_key), asked_for, pin).await;
    let complete = CompleteSignInRequest {
        session_id: session,
        confirmation: Some(sealed(phone_key, &content, &envelope)),
        passkey: None,
        replaced_device_id: None,
    };
    let asked = admitted::<sign::CompleteSignIn>(Caller::Public).unwrap();
    let done = world
        .identity
        .complete_sign_in(&mut ctx, &asked, complete)
        .await;
    done.unwrap();
    Joined { device, session }
}

/// Opens the main wallet of a person.
pub(crate) async fn open_wallet(world: &World, party: PartyId) -> WalletId {
    let opening = Opening {
        key: world.key(),
        kind: WalletKind::Customer,
        purpose: WalletPurpose::Main,
        currency: etb(),
        owner: EntityRef::parse(&party.to_string()).unwrap(),
        signing: None,
        holders: Vec::new(),
        evidence: Evidence {
            class: code("confirmation"),
            hash: [7; 32],
            confirmed_by: Some(party),
        },
    };
    let opened = world
        .context(&world.engine_db, "movement")
        .transaction(Cause::operation("wallet.Test"), async |tx| {
            world.wallets.open(tx, &opening).await
        })
        .await
        .unwrap();
    opened.wallet_id
}

/// A wallet of two persons of which both have to confirm a debit.
pub(crate) async fn open_joint(world: &World, owner: PartyId, other: PartyId) -> WalletId {
    let opening = Opening {
        key: world.key(),
        kind: WalletKind::Customer,
        purpose: WalletPurpose::Joint,
        currency: etb(),
        owner: EntityRef::parse(&owner.to_string()).unwrap(),
        signing: Some(WalletSigning::All),
        holders: vec![Proposed {
            party_id: other,
            right: WalletHolderRight::JointHolder,
            relation_id: None,
        }],
        evidence: Evidence {
            class: code("confirmation"),
            hash: [7; 32],
            confirmed_by: Some(owner),
        },
    };
    let mut context = world.context(&world.engine_db, "movement");
    let opened = context
        .transaction(Cause::operation("wallet.Test"), async |tx| {
            world.wallets.open(tx, &opening).await
        })
        .await
        .unwrap();
    context
        .transaction(Cause::operation("wallet.Test"), async |tx| {
            world
                .wallets
                .answer_invitation(tx, opened.wallet_id, other, true)
                .await
        })
        .await
        .unwrap();
    opened.wallet_id
}

/// `party.SetStatus` as staff of risk would: from here on the party is restricted.
pub(crate) async fn restrict(world: &World, party: PartyId) {
    let set = party!(
        world,
        set_status,
        SetStatus,
        [
            ("partyId", Value::from(party.to_string())),
            ("state", Value::from("PARTY_STATE_RESTRICTED")),
            ("reasonCode", Value::from("review")),
            ("source", Value::from("PARTY_RESTRICTION_SOURCE_RISK")),
        ]
    );
    assert_eq!(set.state, PartyState::Restricted);
}

/// What the comparison with the lists receives: the names as they are kept.
pub(crate) async fn names_of(world: &World, party: PartyId) -> Vec<(PartyNameScript, String)> {
    let operation = parties::op::Get::OPERATION;
    let access = operation
        .access
        .iter()
        .find(|a| a.caller == Caller::System)
        .unwrap();
    let ask = Ask::by(operation, access).from_module(Module::Risk);
    let asked = Admitted::<parties::op::Get>::check(&ask.call().unwrap()).unwrap();
    let wanted = [
        ("partyId", Value::from(party.to_string())),
        ("purpose", Value::from("screening")),
        ("fields", Value::from(vec!["names"])),
    ];
    let mut ctx = world.context(&world.people_db, "risk");
    let read = world.parties.get(&mut ctx, &asked, request(wanted)).await;
    let given = |name: &parties::PartyName| {
        let given = name.given.as_ref().unwrap();
        given.reveal_for(&Compare).clone()
    };
    let names = read.unwrap().data.names;
    names.iter().map(|n| (n.script, given(n))).collect()
}

struct Compare;

impl Purpose for Compare {
    fn name(&self) -> &'static str {
        "test.compare"
    }
}
