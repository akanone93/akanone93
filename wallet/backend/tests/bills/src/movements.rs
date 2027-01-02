// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
//! `payments::Payments` over the engine of `movement`. What `movement` answers is checked
//! against what was asked; what it cannot carry is refused.

use core::fmt::Write as _;
use core::time::Duration;

use kit_contract::{
    Admitted, Call, Code, Declared, EntityRef, Halt, Halted, Principal, UuidText, Wire as _,
};
use kit_db::Context;
use kit_errors::GeneralError;
use kit_ids::{Instant, QuoteId};
use movement::{
    Engine, Fault, GetStateRequest, GetStateResponse, MovementAmountMode, MovementApprovalLevel,
    MovementEndpoint, MovementEndpointKind, MovementError, MovementLookup, MovementOutcome,
    MovementPayer, MovementQuote, MovementState, QuoteRequest, op,
};
use payments::{
    Answered, Down, MovementNews, PaymentQuote, PaymentSource, Payments, QuoteAsk, Quoted, Standing,
};

/// What the program gives the adapter. No answer is no.
pub trait Desk: Send + Sync {
    /// A context over the database of `movement`.
    fn context(&self) -> Option<Context>;
    /// The end of the time for a call.
    fn deadline(&self) -> Instant;
    /// The admission with which `payments` itself reads the state of a movement.
    fn reading(&self) -> Option<Admitted<op::GetState>>;
    /// The `xac_` ID under which the vault keeps this account at the biller for the caller.
    fn payee(
        &self,
        principal: &Principal,
        biller: &str,
        reference: &str,
        key: [u8; 16],
    ) -> impl Future<Output = Option<String>> + Send;
}

/// The engine of movements as `payments` sees it.
pub struct Movements<D> {
    engine: Engine,
    desk: D,
}

impl<D: Desk> Movements<D> {
    /// The adapter over this engine.
    pub const fn new(engine: Engine, desk: D) -> Self {
        Self { engine, desk }
    }
}

fn away() -> Halted {
    GeneralError::DependencyUnavailable {
        after: Duration::from_secs(1),
    }
    .into()
}

fn halted(fault: Fault) -> Halted {
    match fault {
        Fault::Refused(refused) => Halt::<MovementError>::from(refused).into(),
        Fault::General(general) => general.into(),
        _ => away(),
    }
}

/// The same bytes give the same key, so a repeat gives the same quote.
pub(crate) fn key_text(key: [u8; 16]) -> Option<UuidText> {
    let mut bytes = key;
    if let Some(version) = bytes.get_mut(6) {
        *version = (*version & 0x0f) | 0x80;
    }
    if let Some(variant) = bytes.get_mut(8) {
        *variant = (*variant & 0x3f) | 0x80;
    }
    let mut text = String::with_capacity(36);
    for (at, byte) in bytes.iter().enumerate() {
        if matches!(at, 4 | 6 | 8 | 10) {
            text.push('-');
        }
        write!(text, "{byte:02x}").ok()?;
    }
    UuidText::parse(&text).ok()
}

fn endpoint(kind: MovementEndpointKind, reference: &str) -> Result<MovementEndpoint, Halted> {
    Ok(MovementEndpoint {
        kind,
        reference: Some(EntityRef::parse(reference).map_err(|_| away())?),
        account_id: None,
        account_code: None,
    })
}

/// The request to `movement` for a bill, a prepaid purchase or airtime from a wallet, paid to
/// the vault entry `payee`.
///
/// # Errors
///
/// Refused for a payment that the request of `movement` cannot carry: a shop, a till, a code,
/// a tip, or money from anything else than a wallet.
pub fn request_of(ask: &QuoteAsk, payee: &str) -> Result<QuoteRequest, Halted> {
    let sent_out = matches!(
        ask.movement_type,
        "bill_payment" | "prepaid_purchase" | "airtime_purchase"
    );
    let PaymentSource::WalletId(wallet) = &ask.source else {
        return Err(GeneralError::NotAllowed.into());
    };
    if !sent_out || ask.shop.is_some() || ask.tip.is_some() {
        return Err(GeneralError::NotAllowed.into());
    }
    Ok(QuoteRequest {
        movement_type: Code::parse(ask.movement_type).map_err(|_| away())?,
        source: endpoint(MovementEndpointKind::Wallet, &wallet.to_string())?,
        destination: endpoint(MovementEndpointKind::Biller, payee)?,
        amount_mode: MovementAmountMode::Send,
        amount: ask.amount,
        parts: Vec::new(),
        structured_reference: None,
        second_person: None,
        service_step: false,
        parent_id: None,
        relation: None,
        mandate: None,
        counter: None,
        counter_receiver: None,
    })
}

/// The quote of `movement` in the form of `payments`, if it is for what was asked.
///
/// # Errors
///
/// The other part is unavailable if the quote names another type, source, destination or
/// amount, or has not the form of a payment quote.
pub fn quoted_of(ask: &QuoteAsk, payee: &str, quote: &MovementQuote) -> Result<Quoted, Halted> {
    let asked = request_of(ask, payee)?;
    let same_end = |a: &MovementEndpoint, b: &MovementEndpoint| {
        a.kind == b.kind
            && a.reference.as_ref().map(ToString::to_string)
                == b.reference.as_ref().map(ToString::to_string)
            && a.account_id.is_none()
            && a.account_code.is_none()
    };
    let same = quote.movement_type == asked.movement_type
        && quote.amount == asked.amount
        && same_end(&quote.source, &asked.source)
        && same_end(&quote.destination, &asked.destination);
    if !same {
        return Err(away());
    }
    Ok(Quoted {
        source: ask.source.clone(),
        biller_id: ask.biller_id.clone(),
        shop: None,
        tip: None,
        quote: translated(quote)?,
    })
}

/// The two quotes have one form but for the level of approval and the payer of a charge, which
/// `payments` holds as codes.
fn translated(quote: &MovementQuote) -> Result<PaymentQuote, Halted> {
    let level = match quote.approval_level {
        MovementApprovalLevel::Session => "session",
        MovementApprovalLevel::Approve => "approve",
        MovementApprovalLevel::ApprovePlus => "approve_plus",
    };
    let mut value = quote.write();
    let fields = value.as_object_mut().ok_or_else(away)?;
    fields.insert("approvalLevel".to_owned(), level.into());
    let charges = fields
        .get_mut("charges")
        .and_then(|list| list.as_array_mut());
    for (charge, of) in charges.into_iter().flatten().zip(&quote.charges) {
        let payer = match of.payer {
            MovementPayer::Source => "source",
            MovementPayer::Receiver => "receiver",
            MovementPayer::Institution => "institution",
        };
        let charge = charge.as_object_mut().ok_or_else(away)?;
        charge.insert("payer".to_owned(), payer.into());
    }
    PaymentQuote::accept(value).map_err(|_| away())
}

/// What became of a quote. An outcome that is not known stays `Started`.
#[must_use]
pub fn standing_of(answer: &GetStateResponse) -> Standing {
    let movement = answer.standing.as_ref().map(|standing| {
        let news = match (standing.outcome, standing.state) {
            (MovementOutcome::Unknown, _)
            | (
                _,
                MovementState::Received
                | MovementState::Checking
                | MovementState::AwaitingApproval
                | MovementState::Held
                | MovementState::Authorised
                | MovementState::Dispatched
                | MovementState::Pending,
            ) => MovementNews::Started,
            (_, MovementState::Completed) => MovementNews::Completed,
            (_, MovementState::Refused) => MovementNews::Refused,
            (_, MovementState::Failed) => MovementNews::Failed,
            (_, MovementState::Cancelled) => MovementNews::Cancelled,
            (_, MovementState::Expired) => MovementNews::Expired,
        };
        (standing.movement_id.to_string(), news)
    });
    Standing {
        movement,
        may_follow: answer.may_follow,
    }
}

impl<D: Desk> Payments for Movements<D> {
    async fn quote<O: Declared>(
        &self,
        admitted: &Admitted<O>,
        key: [u8; 16],
        ask: &QuoteAsk,
    ) -> Result<Quoted, Halted> {
        // Refused before anything is put into the vault.
        request_of(ask, "xac_00000000000000000000000000")?;
        let principal = admitted.principal();
        let payee = self
            .desk
            .payee(principal, &ask.biller_id, &ask.target_ref, key)
            .await
            .ok_or_else(away)?;
        let request = request_of(ask, &payee)?;
        let call = Call::new(principal.clone(), self.desk.deadline())
            .with_key(key_text(key).ok_or_else(away)?)
            .with_features([op::Quote::OPERATION.feature]);
        let asking = Admitted::<op::Quote>::check(&call)?;
        let mut ctx = self.desk.context().ok_or_else(away)?;
        let answer = self.engine.quote(&mut ctx, &asking, request).await;
        quoted_of(ask, &payee, &answer.map_err(halted)?.quote)
    }

    async fn standing(&self, quote_id: &str) -> Answered<Standing> {
        let request = GetStateRequest {
            lookup: MovementLookup::QuoteId(QuoteId::parse(quote_id).map_err(|_| Down)?),
        };
        let admitted = self.desk.reading().ok_or(Down)?;
        let mut ctx = self.desk.context().ok_or(Down)?;
        let answer = self.engine.get_state(&mut ctx, &admitted, request).await;
        Ok(standing_of(&answer.map_err(|_| Down)?))
    }
}
