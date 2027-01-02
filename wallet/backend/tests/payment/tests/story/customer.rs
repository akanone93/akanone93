// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A customer with a phone: joining, being given money, paying and blocking, each through the
//! operations of the modules. The test stands for the app and for the request layer.

use aws_lc_rs::digest::{SHA256, digest};
use identity::{
    BlockAccessRequest, IdentityError, IdentityLevel, RemoveDeviceRequest, SignOutRequest,
    VerifyApprovalRequest, op as sign,
};
use kit_contract::{
    Admitted, Approved, Assurance, Call, Caller, Channel, ContractError, Declared, Device,
    EntityRef, Halt, Halted, Hash, Language, Module, Principal, Session, Strength, UuidText,
};
use kit_db::Cause;
use kit_ids::{ApprovalId, DeviceId, MovementId, PartyId, SessionId, WalletId};
use kit_money::Money;
use ledger::{LedgerPosting, LedgerSide, ModuleName};
use movement::{
    ApproveWithPinRequest, DecideApprovalRequest, ListRequest, Movement, MovementAmountMode,
    MovementApi, MovementDecision, MovementEndpoint, MovementEndpointKind, MovementError,
    MovementEvidence, MovementEvidenceMethod, MovementQuote, MovementShown, MovementWaiting,
    QuoteRequest, op,
};
use proofs::PinPurpose;
use wallets::{Line, Place};

use crate::canonical::canonical;
use crate::join::{onboard, open_wallet, sign_in};
use crate::phone::{Key, b64, envelope, sealed, signed};
use crate::world::{LINES, RELEASE, World, code, deadline, etb, hex};

/// The code of a refusal as it is answered to the caller.
pub(crate) fn code_of<E: ContractError>(halt: Halt<E>) -> String {
    match halt.pass() {
        Halted::Refused(refused) => refused.failure.code().to_string(),
        Halted::Unknown(_) => "unknown".to_owned(),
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

/// What an operation of the sign-in or of the engine says, as the request layer admits it.
fn module<O: Declared>(world: &World, key: kit_contract::UuidText) -> Admitted<O> {
    let purpose = Module::Movement.purposes()[0];
    let principal = Principal::module(world.cell, Module::Movement, purpose).unwrap();
    Admitted::check(&Call::new(principal, deadline()).with_key(key)).unwrap()
}

/// A quote with its approval, ready to be submitted.
#[derive(Clone)]
pub(crate) struct Ready {
    pub(crate) request: ApproveWithPinRequest,
    pub(crate) approval: ApprovalId,
    content: Vec<u8>,
    pub(crate) key: UuidText,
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
        key: UuidText,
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
        self.quote_to(world, to, units).await
    }

    pub(crate) async fn quote_to(
        &self,
        world: &World,
        to: WalletId,
        units: i64,
    ) -> Result<MovementQuote, Halt<MovementError>> {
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
            counter: None,
            counter_receiver: None,
        };
        let asked = self.admitted::<op::Quote>(world, None, world.key());
        let mut ctx = world.context(&world.engine_db, "movement");
        let answer = MovementApi::quote(&world.engine, &mut ctx, &asked, request).await;
        answer.map(|answer| answer.quote)
    }

    /// The request of the app for this quote with this PIN, with an approval that nobody has
    /// given: what a taken-over request layer would hand to the engine.
    pub(crate) async fn prepare(&self, world: &World, quote: &MovementQuote, pin: &str) -> Ready {
        let content = canonical(quote).into_bytes();
        let who = (self.party, &self.phone.0);
        let envelope = envelope(world, who, (&content, PinPurpose::Approve), pin).await;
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
        Ready {
            request: ApproveWithPinRequest {
                quote_id: quote.quote_id,
                evidence,
                envelope: b64(&envelope),
                input_statement: None,
                confirm_duplicate: true,
            },
            approval: ApprovalId::new(&kit_ids::SystemClock, &kit_ids::SystemRandom),
            content,
            key: world.key(),
        }
    }

    /// The person confirms the quote with this PIN: `identity` checks it, stores the evidence
    /// and gives the approval.
    pub(crate) async fn approve(
        &self,
        world: &World,
        quote: &MovementQuote,
        pin: &str,
    ) -> Result<Ready, Halt<IdentityError>> {
        let mut ready = self.prepare(world, quote, pin).await;
        let envelope = kit_contract::Base64::as_str(&ready.request.envelope).to_owned();
        let envelope = payment::text::decode(&envelope).unwrap();
        let request = VerifyApprovalRequest {
            operation: code("movement.ApproveWithPin"),
            action_key: ready.key.clone(),
            party_id: self.party,
            content: b64(&ready.content),
            level: IdentityLevel::Approve,
            confirmations: vec![sealed(&self.phone.0, &ready.content, &envelope)],
            approval_id: None,
            movement_id: None,
        };
        let asked = module::<sign::VerifyApproval>(world, ready.key.clone());
        let mut ctx = world.context(&world.identity_db, "identity");
        let verified = world
            .identity
            .verify_approval(&mut ctx, &asked, request)
            .await?;
        ready.approval = verified.approval_id;
        Ok(ready)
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

    /// `movement.DecideApproval`: confirms what the payer has submitted, as a second holder.
    pub(crate) async fn confirm(&self, world: &World, of: &Ready, movement: &Movement) -> Movement {
        let mut mine = of.clone();
        mine.approval = ApprovalId::new(&kit_ids::SystemClock, &kit_ids::SystemRandom);
        let hash: String = hex(digest(&SHA256, &mine.content).as_ref());
        let act = mine.request.evidence.content.act.as_str().to_owned();
        let approval = Some((&mine, Hash::parse(&hash).unwrap(), act.as_str()));
        let asked = self.admitted::<op::DecideApproval>(world, approval, world.key());
        let request = DecideApprovalRequest {
            waiting: MovementWaiting::MovementId(movement.movement_id),
            decision: MovementDecision::Approve,
            evidence: Vec::new(),
            wallet_id: None,
        };
        let mut ctx = world.context(&world.engine_db, "movement");
        let answer = MovementApi::decide_approval(&world.engine, &mut ctx, &asked, request).await;
        answer.unwrap().movement.unwrap()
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
            to_decide: false,
        };
        let mut ctx = world.context(&world.engine_db, "movement");
        let answer = MovementApi::list(&world.engine, &mut ctx, &asked, request).await;
        answer.unwrap().movements
    }

    /// `identity.RemoveDevice` of the own phone, from the own session.
    pub(crate) async fn remove_phone(&self, world: &World) {
        let asked = self.admitted::<sign::RemoveDevice>(world, None, world.key());
        let request = RemoveDeviceRequest {
            device_id: self.device,
        };
        let mut ctx = world.context(&world.identity_db, "identity");
        let done = world
            .identity
            .remove_device(&mut ctx, &asked, request)
            .await;
        done.unwrap();
    }

    /// `identity.SignOut` of the own session.
    pub(crate) async fn sign_out(&self, world: &World) {
        let asked = self.admitted::<sign::SignOut>(world, None, world.key());
        let mut ctx = world.context(&world.identity_db, "identity");
        let done = world
            .identity
            .sign_out(&mut ctx, &asked, SignOutRequest {})
            .await;
        done.unwrap();
    }

    /// `identity.BlockAccess` of the own access.
    pub(crate) async fn block(&self, world: &World) {
        let asked = self.admitted::<sign::BlockAccess>(world, None, world.key());
        let request = BlockAccessRequest {
            party_id: None,
            reason_code: code("lost_phone"),
            read_until: None,
        };
        let mut ctx = world.context(&world.identity_db, "identity");
        let done = world.identity.block_access(&mut ctx, &asked, request).await;
        done.unwrap();
    }
}
