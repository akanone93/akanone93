// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Money received (`movement.ReceivePayment`, MOV-030 to MOV-034).
//!
//! The movement, its reference and the decision are stored first, the booking second. A program
//! that stops between them leaves nothing booked; the next report of the network or the job
//! (`arriving.rs`) carries on.

use kit_contract::{Admitted, Caller};
use kit_db::{Cause, Context, DbError, Digest, ProofClass, Tx, Work};
use kit_flow::{Boundary, Moment};
use kit_ids::{Instant, MovementId, WalletId};
use kit_money::Money;
use ledger::LedgerSide;
use pricing_limits::{CodeField, LimitRequest, Reserved};
use wallets::WalletSides;
use wallets::provider::{PostRequest, ProviderAccount, ProviderLine, ProviderPlace};

use crate::booking::{CLAIMED, POST, PROLONG};
use crate::engine::{Fault, row};
use crate::journal::invalid;
use crate::ports::{Rules, Screened, WalletFacts};
use crate::price::pricing_code;
use crate::process::step;
use crate::queries::{DecideIncoming, Incoming, LockMovement};
use crate::reason::registered;
use crate::returns::RETURN;
use crate::stored::{Stored, load};
use crate::{
    Engine, MovementError, MovementStanding, MovementState, ReceivePaymentRequest,
    ReceivePaymentResponse, op,
};

/// What a genuine statement `inbound` of a connector says. It is personal data: no `Debug`.
#[derive(Clone)]
pub struct Arrival {
    /// The connector that signed it.
    pub connector: String,
    /// The reference of the network, one for each payment.
    pub network_ref: String,
    /// The type that the account of this connector stands for.
    pub movement_type: String,
    /// What came in.
    pub amount: Money,
    /// The number of the receiver as the network gave it.
    pub to: String,
    /// Whether the rules of the network allow to reject the payment.
    pub may_reject: bool,
    /// For a `return` only: the reference under which the network took the money that now
    /// comes back (MOV-045).
    pub original_ref: Option<String>,
}

/// The wallet that a number names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Named {
    /// The wallet.
    pub wallet: WalletId,
    /// Whether it is closed.
    pub closed: bool,
}

/// Money that needs a person to look at it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ArrivalCase {
    /// The movement of the payment.
    pub movement: MovementId,
    /// `receiver`, `closed`, `blocked`, `type`, `screening`, `limit` or `conflict`.
    pub why: &'static str,
}

/// What the engine needs to take money in.
pub trait Arrivals: Send + Sync {
    /// Reads a statement with the library of proofs. Nothing if it is not a genuine and current
    /// statement `inbound` of the connector that belongs to the account it arrives at.
    fn read(&self, connector: &str, statement: &str) -> Option<Arrival>;

    /// Reads a statement of a card clearing or a chargeback with the library of proofs. Nothing
    /// if it is not genuine and current; as delivered nothing is.
    fn stated(&self, _statement: &str) -> Option<crate::Stated> {
        None
    }

    /// The wallet with this number.
    fn named<'t>(&'t self, tx: &'t mut Tx<'_>, number: &'t str)
    -> Work<'t, Option<Named>, DbError>;

    /// Opens the exception, in the transaction that makes it necessary.
    fn open_case<'t>(&'t self, tx: &'t mut Tx<'_>, case: ArrivalCase) -> Work<'t, (), DbError>;
}

/// The account of the institution at which this type of money arrives.
pub(crate) fn arriving_at(movement_type: &str) -> Option<&'static str> {
    match movement_type {
        "instant_in" | "return" => Some("1100"),
        "remit_in" => Some("1120"),
        "bank_transfer_in" => Some("1200"),
        _ => None,
    }
}

/// What becomes of the money.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Decision {
    Credit,
    Suspense,
    Unclaimed,
    Rejected,
}

impl Decision {
    const fn code(self) -> &'static str {
        match self {
            Self::Credit => "credit",
            Self::Suspense => "suspense",
            Self::Unclaimed => "unclaimed",
            Self::Rejected => "rejected",
        }
    }

    fn of(code: &str) -> Option<Self> {
        [
            Self::Credit,
            Self::Suspense,
            Self::Unclaimed,
            Self::Rejected,
        ]
        .into_iter()
        .find(|decision| decision.code() == code)
    }

    /// The step of the key of its posting: another posting never has the same key.
    pub(crate) const fn key(self) -> u8 {
        match self {
            Self::Credit | Self::Rejected => POST,
            Self::Suspense => CLAIMED,
            Self::Unclaimed => PROLONG,
        }
    }
}

const WHYS: [&str; 7] = [
    "receiver",
    "closed",
    "blocked",
    "type",
    "screening",
    "limit",
    "above",
];

/// Where a report leads.
pub(crate) enum Next {
    /// Nothing is left to book.
    Nothing(MovementId),
    /// The report does not agree with the first one.
    Conflict,
    Book(Box<Stored>, Decision),
}

impl Engine {
    /// Gives the engine its way to take money in. Without it every report is refused.
    #[must_use]
    pub fn with_arrivals(mut self, arrivals: std::sync::Arc<dyn Arrivals>) -> Self {
        self.arrivals = Some(arrivals);
        self
    }

    pub(crate) fn arrivals(&self) -> Result<&dyn Arrivals, Fault> {
        match &self.arrivals {
            Some(arrivals) => Ok(arrivals.as_ref()),
            None => Err(MovementError::EvidenceMissing.into()),
        }
    }

    /// Books money that a connector has seen come in: one movement for each reference of the
    /// network, and only with its signed statement.
    ///
    /// # Errors
    ///
    /// `EvidenceMissing` without a genuine statement, `IllegalTransition` for a second report
    /// with other facts, and a failure of the database; a repeat carries on.
    pub async fn receive_payment(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ReceivePayment>,
        request: ReceivePaymentRequest,
    ) -> Result<ReceivePaymentResponse, Fault> {
        let principal = admitted.principal();
        if principal.caller() != Caller::Connector {
            return Err(MovementError::TypeNotAvailable.into());
        }
        let name = principal.name();
        let signed = request.statement.as_str();
        let arrival = self
            .arrivals()?
            .read(&name, signed)
            .filter(|arrival| arrival.connector == name)
            .filter(|arrival| arriving_at(&arrival.movement_type).is_some())
            .filter(|arrival| arrival.amount.require_positive().is_ok())
            .filter(|arrival| arrival.original_ref.is_none() || arrival.movement_type == RETURN)
            .ok_or(MovementError::EvidenceMissing)?;
        let cause = Cause::operation("movement.ReceivePayment");
        self.boundaries.step_boundary(Boundary::new(
            "movement.ReceivePayment",
            "receive_payment",
            Moment::BeforeChange,
        ));
        let taken = ctx.transaction_boxed(cause, |tx| Box::pin(self.arrive(tx, &arrival, signed)));
        let id = match taken.await? {
            Next::Nothing(id) => id,
            Next::Conflict => return Err(MovementError::IllegalTransition.into()),
            Next::Book(stored, decision) => {
                self.point()?;
                self.book_arrival(ctx, &stored, decision).await?;
                stored.movement.movement_id
            }
        };
        let cause = Cause::operation("movement.ReceivePayment");
        self.boundaries.step_boundary(Boundary::new(
            "movement.ReceivePayment",
            "receive_payment",
            Moment::BeforeChange,
        ));
        let found = ctx
            .transaction_boxed(cause, |tx| Box::pin(load(tx, id)))
            .await?;
        let movement = found.ok_or(Fault::Damaged("movement"))?.movement;
        Ok(ReceivePaymentResponse {
            standing: MovementStanding {
                movement_id: id,
                state: movement.state,
                outcome: movement.outcome,
                reason: movement.reason,
            },
        })
    }

    /// Stores the reference and decides what becomes of the money.
    async fn arrive(
        &self,
        tx: &mut Tx<'_>,
        arrival: &Arrival,
        signed: &str,
    ) -> Result<Next, Fault> {
        let (id, conflict) = self.keep_arrival(tx, arrival, signed).await?;
        if conflict {
            let case = ArrivalCase {
                movement: id,
                why: "conflict",
            };
            self.arrivals()?.open_case(tx, case).await?;
            return Ok(Next::Conflict);
        }
        self.settle_arrival(tx, id, arrival).await
    }

    /// Decides what becomes of money whose reference is stored and that is not booked.
    pub(crate) async fn settle_arrival(
        &self,
        tx: &mut Tx<'_>,
        id: MovementId,
        arrival: &Arrival,
    ) -> Result<Next, Fault> {
        let ids = [row(id.to_bytes())];
        let states = tx.lock::<LockMovement>(&ids).await?;
        let state = states.into_iter().find_map(|(state,)| state);
        let from = state.as_deref().and_then(MovementState::of);
        let Some(from @ (MovementState::Received | MovementState::Checking)) = from else {
            return Ok(Next::Nothing(id));
        };
        let stored = load(tx, id).await?.ok_or(Fault::Damaged("movement"))?;
        let before = tx.all::<Incoming>((ids[0],)).await?;
        let before = before.into_iter().find_map(|(decision, why)| {
            let decision = Decision::of(&decision?)?;
            let why = why.and_then(|why| WHYS.into_iter().find(|known| *known == why));
            Some((decision, why))
        });
        let now = self.now();
        if from == MovementState::Received {
            step(tx, id, (from, MovementState::Checking), None, now).await?;
        }
        let why = self.obstacle(tx, &stored, arrival, before).await?;
        let decision = match why {
            None => Decision::Credit,
            // The source of the original is closed: it waits for them as unclaimed (MOV-045).
            Some("closed") if arrival.movement_type == RETURN => Decision::Unclaimed,
            // What screening holds stays here until a decision (MOV-033).
            Some("screening") => Decision::Suspense,
            Some(_) if arrival.may_reject => Decision::Rejected,
            Some(_) => Decision::Suspense,
        };
        let kept = tx
            .optional::<DecideIncoming>((ids[0], decision.code(), why))
            .await?;
        if kept != Some((true,)) {
            return Err(MovementError::IllegalTransition.into());
        }
        if decision == Decision::Rejected {
            let reason = registered(&MovementError::DestinationNotUsable);
            let ends = (MovementState::Checking, MovementState::Refused);
            self.unreserve(tx, id).await?;
            step(tx, id, ends, Some(&reason), now).await?;
            self.announce(tx, id).await?;
            return Ok(Next::Nothing(id));
        }
        Ok(Next::Book(Box::new(stored), decision))
    }

    /// Why the receiver cannot be credited now; nothing if it can.
    async fn obstacle(
        &self,
        tx: &mut Tx<'_>,
        stored: &Stored,
        arrival: &Arrival,
        before: Option<(Decision, Option<&'static str>)>,
    ) -> Result<Option<&'static str>, Fault> {
        let number = match self.receiver_number(tx, stored, arrival, before).await? {
            Ok(number) => number,
            Err(why) => return Ok(Some(why)),
        };
        let number = number.as_str();
        let Some(named) = self.arrivals()?.named(tx, number).await? else {
            return Ok(Some("receiver"));
        };
        let Some(facts) = self.facts(tx, named.wallet, number).await? else {
            return Ok(Some("receiver"));
        };
        // The receiver of the movement never changes.
        if row(named.wallet.to_bytes()) != stored.destination {
            return Ok(Some("receiver"));
        }
        if named.closed {
            return Ok(Some("closed"));
        }
        let balance = self.parts.wallets.balance(tx, named.wallet).await?;
        if balance.booked.currency() != arrival.amount.currency() {
            return Ok(Some("receiver"));
        }
        // A float is filled at a counter; from outside only its own money comes back.
        if balance.kind == wallets::WalletKind::AgentFloat && arrival.movement_type != "return" {
            return Ok(Some("type"));
        }
        let held = matches!(before, Some((_, Some("screening"))));
        let blocked = matches!(
            balance.blocked_sides,
            WalletSides::Incoming | WalletSides::Both
        );
        if held || blocked {
            return Ok(Some(if held { "screening" } else { "blocked" }));
        }
        // The limits of an accepted credit are reserved already.
        if matches!(before, Some((Decision::Credit, _))) {
            return Ok(None);
        }
        let rules = self
            .parts
            .configuration
            .rules(&arrival.movement_type, arrival.amount.currency());
        let Some(rules) = rules else {
            return Ok(Some("type"));
        };
        let screened = self
            .parts
            .screening
            .screen(tx, stored.party, facts.owner, arrival.amount)
            .await?;
        if screened != Screened::Clear {
            return Ok(Some("screening"));
        }
        let fits = self
            .reserve_arrival(tx, &rules, stored, &facts, balance.booked)
            .await?;
        Ok((!fits).then_some("limit"))
    }

    /// Reserves what the receiver may still receive (MOV-032).
    async fn reserve_arrival(
        &self,
        tx: &mut Tx<'_>,
        rules: &Rules,
        stored: &Stored,
        facts: &WalletFacts,
        booked: Money,
    ) -> Result<bool, Fault> {
        let movement = &stored.movement;
        let at =
            Instant::from_unix_millis(stored.created_ms).map_err(|_| Fault::Damaged("instant"))?;
        let named = pricing_code(movement.movement_type.as_str())?;
        let mut side = facts.limits.clone();
        // No channel is told: every limit that asks for one applies.
        side.facts = side
            .facts
            .with(CodeField::MovementType, named.clone())
            .with(CodeField::Role, pricing_code("customer")?);
        let amount = movement.amount.require_positive()?;
        let request = LimitRequest {
            movement_type: named,
            at,
            sent: amount,
            received: amount,
            source: None,
            receiver: Some(side),
            receiver_approves: false,
            counterparty: Some(pricing_code("network")?),
            fulfilled: std::collections::BTreeSet::new(),
            free: None,
        };
        let pricing = &self.parts.pricing;
        let locked = pricing
            .lock_limits(tx, &rules.limits, &rules.rates, request)
            .await?;
        let balance = locked.needs_balance().then_some(booked);
        let reserved = pricing
            .reserve_limits(tx, &rules.rates, locked, movement.movement_id, balance)
            .await?;
        Ok(matches!(reserved, Reserved::Yes))
    }

    pub(crate) async fn book_arrival(
        &self,
        ctx: &mut Context,
        stored: &Stored,
        decision: Decision,
    ) -> Result<(), Fault> {
        let movement = &stored.movement;
        let created =
            Instant::from_unix_millis(stored.created_ms).map_err(|_| Fault::Damaged("instant"))?;
        let value_date = self
            .parts
            .zone
            .business_date(created, self.parts.closing)
            .map_err(|_| Fault::Damaged("instant"))?;
        let account = |of: &str| -> Result<ProviderPlace, Fault> {
            Ok(ProviderPlace::Account(ProviderAccount {
                account_code: kit_contract::Code::parse(of).map_err(|_| invalid())?,
                owner_ref: None,
            }))
        };
        let from = arriving_at(movement.movement_type.as_str()).ok_or_else(invalid)?;
        let to = match decision {
            Decision::Credit => ProviderPlace::Wallet(
                WalletId::from_bytes(*stored.destination.as_bytes()).map_err(|_| invalid())?,
            ),
            Decision::Suspense => account("2900")?,
            Decision::Unclaimed => account("2600")?,
            Decision::Rejected => return Err(invalid()),
        };
        let line = |place, side| ProviderLine {
            place,
            side,
            amount: movement.amount,
        };
        let request = PostRequest {
            movement_id: movement.movement_id,
            r#type: movement.movement_type.clone(),
            lines: vec![
                line(account(from)?, LedgerSide::Debit),
                line(to, LedgerSide::Credit),
            ],
            value_date,
            approved_by: Vec::new(),
        };
        let id = movement.movement_id;
        let proof = (ProofClass::Inbound, Digest::new(stored.approval_hash));
        self.post_arrival(ctx, id, proof, stored, decision, request)
            .await
    }

    /// Ends the movement in the transaction that books the money.
    /// Nothing is booked if another report has decided otherwise since.
    pub(crate) async fn arrived(
        &self,
        tx: &mut Tx<'_>,
        id: MovementId,
        booked: Decision,
    ) -> Result<bool, Fault> {
        use MovementState::{Authorised, Checking, Completed, Held};
        let ids = [row(id.to_bytes())];
        let states = tx.lock::<LockMovement>(&ids).await?;
        let state = states.into_iter().find_map(|(state,)| state);
        if state.as_deref().and_then(MovementState::of) != Some(Checking) {
            return Ok(false);
        }
        let kept = tx.all::<Incoming>((ids[0],)).await?;
        let (decision, why) = kept
            .into_iter()
            .find_map(|(decision, why)| Some((Decision::of(&decision?)?, why)))
            .ok_or(Fault::Damaged("movement"))?;
        if decision != booked {
            // Taken back and not kept: the next report or the job books what is decided now.
            return Err(MovementError::IllegalTransition.into());
        }
        let now = self.now();
        match decision {
            Decision::Credit => {
                self.parts.pricing.confirm_limits(tx, id).await?;
                step(tx, id, (Checking, Authorised), None, now).await?;
                step(tx, id, (Authorised, Completed), None, now).await?;
            }
            // Nobody can use what stands here: no operation moves a held movement of this kind.
            Decision::Suspense => step(tx, id, (Checking, Held), None, now).await?,
            Decision::Unclaimed => {
                step(tx, id, (Checking, Authorised), None, now).await?;
                step(tx, id, (Authorised, Completed), None, now).await?;
            }
            Decision::Rejected => return Ok(false),
        }
        if decision != Decision::Credit {
            self.unreserve(tx, id).await?;
            let why = why.and_then(|why| WHYS.into_iter().find(|known| *known == why));
            let case = ArrivalCase {
                movement: id,
                why: why.ok_or(Fault::Damaged("movement"))?,
            };
            self.arrivals()?.open_case(tx, case).await?;
        }
        // What is held has no event: nobody is told of money that nobody can use.
        if decision != Decision::Suspense {
            self.announce(tx, id).await?;
        }
        Ok(true)
    }
}
