// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A customer with a phone: joining, signing in, being given money and paying, each through
//! the operations of the modules. The test stands for the app and for the request layer.

use aws_lc_rs::digest::{SHA256, digest};
use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair as _};
use identity::{
    AddProofRequest, CompleteSignInRequest, IdentityConfirmation, IdentityError, IdentityFaceCheck,
    IdentityLevel, IdentityProof, IdentitySealedPin, IdentitySignInStart, RegisterDeviceRequest,
    SendCodeRequest, StartSignInRequest, VerifyApprovalRequest, op as sign,
};
use kit_contract::testing::admitted;
use kit_contract::{
    Admitted, Approved, Assurance, Base64, Call, Caller, Channel, Declared, Device, EntityRef,
    Halt, Hash, Language, Module, Principal, Reading, Session, Strength, Token, Value, Wire,
};
use kit_db::{Cause, DbError};
use kit_ids::{ApprovalId, DeviceId, MovementId, PartyId, SessionId, WalletId};
use kit_money::Money;
use ledger::{LedgerPosting, LedgerSide, ModuleName};
use movement::{
    ApproveWithPinRequest, ListRequest, Movement, MovementAmountMode, MovementApi,
    MovementEndpoint, MovementEndpointKind, MovementError, MovementEvidence,
    MovementEvidenceMethod, MovementQuote, MovementShown, QuoteRequest, op,
};
use parties::{PartyApi, PartyState};
use payment::text::{decode, encode};
use proofs::{
    Binding, Channel as At, Entry as Act, PersonKey, PinPurpose, Shown, SignedBytes, Word as _,
};
use wallet_pin::{CallKey, Entry, GetNumber, Maker, Personal, SetPin};
use wallets::{Evidence, Line, Opening, Place, WalletKind, WalletPurpose};

use crate::canonical::canonical;
use crate::pinside::{CELL, later, w};
use crate::seal::Sheet;
use crate::world::{LINES, RELEASE, World, code, deadline, etb, hex};

/// A key in the secure hardware of a phone.
pub(crate) struct Key(EcdsaKeyPair);

impl Key {
    fn new() -> Self {
        Self(EcdsaKeyPair::generate(&ECDSA_P256_SHA256_FIXED_SIGNING).unwrap())
    }

    fn public(&self) -> [u8; 65] {
        self.0.public_key().as_ref().try_into().unwrap()
    }

    fn thumbprint(&self) -> proofs::Hash {
        PersonKey::new(&self.public()).unwrap().thumbprint()
    }

    fn sign(&self, bytes: &[u8]) -> Vec<u8> {
        let signature = self.0.sign(&SystemRandom::new(), bytes).unwrap();
        signature.as_ref().to_vec()
    }
}

#[derive(Clone)]
pub(crate) struct Customer {
    pub(crate) party: PartyId,
    pub(crate) number: String,
    pub(crate) pin: &'static str,
    pub(crate) device: DeviceId,
    pub(crate) session: SessionId,
    pub(crate) wallet: WalletId,
    phone: std::sync::Arc<(Key, Key)>,
}

fn b64(bytes: &[u8]) -> Base64 {
    Base64::parse(&encode(bytes)).unwrap()
}

fn shown() -> String {
    Shown {
        release: w(&hex(&RELEASE)),
        language: w("en"),
        lines: proofs::Hash::from(LINES),
    }
    .write()
    .unwrap()
}

fn signed(content: &[u8]) -> SignedBytes {
    SignedBytes::new(&w(CELL), content, shown().as_bytes())
}

/// What the app does with a PIN: a one-time number, then the envelope to the PIN service.
async fn envelope(
    world: &World,
    (party, phone_key): (PartyId, &Key),
    (content, purpose): (&[u8], PinPurpose),
    pin: &str,
) -> Vec<u8> {
    let signed_hash = signed(content).hash();
    let asked = GetNumber {
        party: Some(w(&party.to_string())),
        purpose,
        signed_hash,
    };
    let number = world.pin.service.get_number(&asked).await.unwrap().number;
    let sheet = Sheet {
        v: "1".into(),
        kid: crate::keys::ENVELOPE_KEY.into(),
        cell: CELL.into(),
        env: "test".into(),
        pin: pin.into(),
        purpose: purpose.write(),
        sh: signed_hash,
        party: party.to_string(),
        // The envelope names the phone by the thumbprint of its phone key.
        device: phone_key.thumbprint().write(),
        nonce: number,
        time: crate::pinside::now().write(),
    };
    sheet.seal(&world.pin.keys.0.envelope_public)
}

fn sealed(key: &Key, content: &[u8], envelope: &[u8]) -> IdentityConfirmation {
    let signature = key.sign(signed(content).as_bytes());
    IdentityConfirmation::SealedPin(IdentitySealedPin {
        envelope: b64(envelope),
        content: b64(content),
        shown: b64(shown().as_bytes()),
        signature: Some(b64(&signature)),
        ussd_input: None,
        to_name: None,
    })
}

/// The first PIN, set on this phone with `PinService::set_pin`.
async fn first_pin(
    world: &World,
    who: (PartyId, DeviceId),
    phone_key: &Key,
    (session, pin): (SessionId, &str),
) {
    let binding = Binding {
        reference: w(&session.to_string()),
        until: later(60_000),
    };
    let entry = async |act: Act| {
        let content = proofs::content(&act, &binding, At::App).unwrap();
        let bytes = content.write().unwrap().into_bytes();
        let purpose = content.act().purpose();
        let envelope = envelope(world, (who.0, phone_key), (&bytes, purpose), pin).await;
        Entry {
            maker: Maker::Phone {
                device: w(&who.1.to_string()),
                phone_key: phone_key.thumbprint(),
            },
            envelope,
            content: bytes,
            shown: shown().into_bytes(),
        }
    };
    let first = entry(Act::PinNew).await;
    let second = entry(Act::PinAgain(proofs::Hash::of(&first.envelope))).await;
    let call = SetPin {
        party: w(&who.0.to_string()),
        first,
        second,
        present: None,
        approval: None,
        proofs: Vec::new(),
        personal: Personal::default(),
    };
    let key = CallKey::read(&world.key().to_string()).unwrap();
    world.pin.service.set_pin(&key, &call).await.unwrap();
}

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
async fn onboard(world: &World, given: &str, number: &str) -> PartyId {
    let name = Value::from_iter([
        ("script", "PARTY_NAME_SCRIPT_LATIN"),
        ("given", given),
        ("family", "Kebede"),
    ]);
    let made = party!(
        world,
        create,
        Create,
        [
            ("kind", Value::from("PARTY_KIND_PERSON")),
            ("dateOfBirth", Value::from("1990-04-02")),
            ("names", Value::from(vec![name.clone()])),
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

struct Joined {
    device: DeviceId,
    session: SessionId,
}

/// Sign-in on a new phone: the number, the phone, the first PIN, the code, the face, the PIN.
async fn sign_in(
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
    let send = SendCodeRequest {
        purpose: identity::IdentityCodePurpose::SignIn,
        session_id: Some(session),
        new_phone: None,
    };
    world
        .identity
        .send_code(&mut ctx, &asked, send)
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
async fn open_wallet(world: &World, party: PartyId) -> WalletId {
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

/// What an operation of the sign-in or of the engine says, as the request layer admits it.
fn module<O: Declared>(world: &World, key: kit_contract::UuidText) -> Admitted<O> {
    let purpose = Module::Movement.purposes()[0];
    let principal = Principal::module(world.cell, Module::Movement, purpose).unwrap();
    Admitted::check(&Call::new(principal, deadline()).with_key(key)).unwrap()
}

/// A quote with its approval, ready to be submitted.
pub(crate) struct Ready {
    pub(crate) request: ApproveWithPinRequest,
    pub(crate) approval: ApprovalId,
    content: Vec<u8>,
    pub(crate) key: kit_contract::UuidText,
}

impl Customer {
    /// A new customer: onboarded, the phone registered and signed in, the wallet open.
    pub(crate) async fn join(world: &World, given: &str, pin: &'static str) -> Self {
        let number = format!("+9997000{:05}", world.next());
        let party = onboard(world, given, &number).await;
        let (phone_key, approval_key) = (Key::new(), Key::new());
        let joined = sign_in(world, party, (&number, pin), (&phone_key, &approval_key)).await;
        Self {
            party,
            number,
            pin,
            device: joined.device,
            session: joined.session,
            wallet: open_wallet(world, party).await,
            phone: std::sync::Arc::new((phone_key, approval_key)),
        }
    }

    /// A staff movement from the bank account: the nearest thing to a top-up that exists.
    pub(crate) async fn fund(&self, world: &World, units: i64) {
        let posting = LedgerPosting {
            source_key: code("unused"),
            movement_id: MovementId::new(&kit_ids::SystemClock, &kit_ids::SystemRandom),
            rule: code("transfer:1"),
            kind: code("transfer"),
            reverses: None,
            business_date: None,
            value_date: None,
            lines: Vec::new(),
            captures: Vec::new(),
        };
        let line = |place, side| Line {
            place,
            side,
            amount: Money::new(etb(), units),
        };
        let lines = [
            line(Place::Account(world.accounts[2]), LedgerSide::Debit),
            line(Place::Wallet(self.wallet), LedgerSide::Credit),
        ];
        let intent = ledger::Intent {
            module: ModuleName::parse("movement").unwrap(),
            key: code(&format!("fund{}", world.next())),
        };
        world
            .context(&world.engine_db, "movement")
            .transaction(Cause::operation("wallet.Test"), async |tx| {
                world
                    .wallets
                    .post(tx, &intent, posting.clone(), &lines, &[])
                    .await
            })
            .await
            .unwrap();
    }

    pub(crate) async fn available(&self, world: &World) -> i64 {
        world
            .context(&world.engine_db, "movement")
            .transaction(Cause::operation("wallet.Test"), async |tx| {
                world.wallets.balance(tx, self.wallet).await
            })
            .await
            .unwrap()
            .available
            .minor_units()
    }

    /// A request of the own session as the request layer admits it.
    pub(crate) fn admitted<O: Declared>(
        &self,
        world: &World,
        approval: Option<(&Ready, Hash, &str)>,
        key: kit_contract::UuidText,
    ) -> Admitted<O> {
        let thumbprint = Hash::parse(&hex(self.phone.0.thumbprint().as_bytes())).unwrap();
        let session = Session::proven(self.session, self.party, thumbprint);
        let approved = approval.map(|(ready, content, act)| {
            Approved::proven(ready.approval, Strength::Approve, code(act), content)
        });
        let principal = Principal::person(
            world.cell,
            Channel::App,
            Caller::Customer,
            session,
            approved,
        )
        .unwrap()
        .on_device(Device {
            id: self.device,
            assurance: Assurance::Al3,
        });
        Admitted::check(&Call::new(principal, deadline()).with_key(key)).unwrap()
    }

    /// Looks the receiver up by their number and asks for a quote to their wallet.
    pub(crate) async fn quote(
        &self,
        world: &World,
        number: &str,
        units: i64,
    ) -> Result<MovementQuote, Halt<MovementError>> {
        let payee = world.receivers.find(number).await.unwrap();
        let to = world.receivers.wallet_of(payee).await.unwrap();
        let endpoint = |wallet: WalletId| MovementEndpoint {
            kind: MovementEndpointKind::Wallet,
            reference: Some(EntityRef::parse(&wallet.to_string()).unwrap()),
            account_id: None,
            account_code: None,
        };
        let request = QuoteRequest {
            movement_type: code("p2p_transfer"),
            source: endpoint(self.wallet),
            destination: endpoint(to),
            amount_mode: MovementAmountMode::Send,
            amount: Money::new(etb(), units),
            parts: Vec::new(),
            structured_reference: None,
            second_person: None,
            service_step: false,
            parent_id: None,
            relation: None,
            mandate: None,
        };
        let asked = self.admitted::<op::Quote>(world, None, world.key());
        let mut ctx = world.context(&world.engine_db, "movement");
        let answer = MovementApi::quote(&world.engine, &mut ctx, &asked, request).await;
        answer.map(|answer| answer.quote)
    }

    /// The person confirms the quote with this PIN: `identity` checks it, stores the evidence
    /// and gives the approval.
    pub(crate) async fn approve(
        &self,
        world: &World,
        quote: &MovementQuote,
        pin: &str,
    ) -> Result<Ready, Halt<IdentityError>> {
        let content = canonical(quote).into_bytes();
        let who = (self.party, &self.phone.0);
        let envelope = envelope(world, who, (&content, PinPurpose::Approve), pin).await;
        let key = world.key();
        let request = VerifyApprovalRequest {
            operation: code("movement.ApproveWithPin"),
            action_key: key.clone(),
            party_id: self.party,
            content: b64(&content),
            level: IdentityLevel::Approve,
            confirmations: vec![sealed(&self.phone.0, &content, &envelope)],
            approval_id: None,
            movement_id: None,
        };
        let asked = module::<sign::VerifyApproval>(world, key.clone());
        let mut ctx = world.context(&world.identity_db, "identity");
        let verified = world
            .identity
            .verify_approval(&mut ctx, &asked, request)
            .await?;
        let digest_of = |value: [u8; 32]| Hash::parse(&hex(&value)).unwrap();
        let seen = MovementShown {
            release: digest_of(RELEASE),
            language: Language::parse("en").unwrap(),
            lines: digest_of(LINES),
        };
        let signature = self.phone.0.sign(signed(&content).as_bytes());
        let evidence = MovementEvidence {
            method: MovementEvidenceMethod::Pin,
            content: quote.content.clone().unwrap(),
            shown: seen,
            challenge: b64(signed(&content).challenge().as_bytes()),
            signature: Some(b64(&signature)),
            key: None,
            device: None,
            pin_proof: None,
            to_name: None,
        };
        Ok(Ready {
            request: ApproveWithPinRequest {
                quote_id: quote.quote_id,
                evidence,
                envelope: b64(&envelope),
                input_statement: None,
                confirm_duplicate: true,
            },
            approval: verified.approval_id,
            content,
            key,
        })
    }

    /// `movement.ApproveWithPin` with the approval that was given for this quote.
    pub(crate) async fn submit(
        &self,
        world: &World,
        ready: &Ready,
    ) -> Result<Movement, Halt<MovementError>> {
        let hash: String = hex(digest(&SHA256, &ready.content).as_ref());
        let act = ready.request.evidence.content.act.as_str().to_owned();
        let approval = Some((ready, Hash::parse(&hash).unwrap(), act.as_str()));
        let asked = self.admitted::<op::ApproveWithPin>(world, approval, ready.key.clone());
        let mut ctx = world.context(&world.engine_db, "movement");
        let request = ready.request.clone();
        let answer = MovementApi::approve_with_pin(&world.engine, &mut ctx, &asked, request).await;
        answer.map(|answer| answer.movement)
    }

    /// The history of the person, the newest first.
    pub(crate) async fn history(&self, world: &World) -> Vec<Movement> {
        let asked = self.admitted::<op::List>(world, None, world.key());
        let request = ListRequest {
            quote_id: None,
            structured_reference: None,
            network_ref: None,
            party_id: None,
            endpoint: None,
            movement_type: None,
            state: None,
            from_amount: None,
            to_amount: None,
            from: None,
            to: None,
            page_size: None,
            page_token: None,
        };
        let mut ctx = world.context(&world.engine_db, "movement");
        let answer = MovementApi::list(&world.engine, &mut ctx, &asked, request).await;
        answer.unwrap().movements
    }
}
