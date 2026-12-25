// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Money for a phone number without a wallet (MOV-100, MOV-102, TRF-024 to TRF-026). The
//! reservation is a journal to `2050`; the claimant takes it with one more, or the end of the
//! lifetime and a cancellation mirror the first. The row of the movement decides.

use std::sync::PoisonError;

use kit_contract::{Admitted, Approval, EntityRef, KeptApproval};
use kit_db::{Cause, Context, DbError, Digest, ProofClass, RowId, Tx, Work};
use kit_errors::GeneralError;
use kit_ids::{ApprovalId, Instant, MovementId, OutsideAccountId, PartyId, WalletId};
use kit_money::Money;
use ledger::LedgerSide;
use pricing_limits::{LimitRequest, PricingError, PricingRefusal};
use wallets::provider::{PostRequest, ProviderLine};

use crate::booking::{Act, CLAIMED, Stopped};
use crate::content::{Payment, canonical, is_name};
use crate::definitions::Definition;
use crate::engine::{CLAIM, Customer, Fault, row};
use crate::events_out::{publish_ended, publish_waiting};
use crate::journal::{definition_of, lines};
use crate::ports::WalletFacts;
use crate::price::{in_app, pricing_code};
use crate::process::step;
use crate::queries::{AcceptClaim, ClaimsDue, LockMovement, OpenClaim};
use crate::stored::{Stored, load};
use crate::submit::proof;
use crate::{
    DecideApprovalRequest, DecideApprovalResponse, Engine, MovementDecision, MovementError,
    MovementState, MovementWaiting, op,
};

/// Who the claimant of a phone number is. `transfers` knows the number (TRF-024).
pub trait Claims: Send + Sync {
    /// Whether this person has the verified phone number of this saved payee now, and may
    /// receive. It is asked inside the transaction of the claim; an error is no.
    fn claimant<'t>(
        &'t self,
        tx: &'t mut Tx<'_>,
        movement: MovementId,
        number: OutsideAccountId,
        person: PartyId,
    ) -> Work<'t, bool, DbError>;
}

/// What one claimant says.
#[derive(Clone)]
pub(crate) struct Taking {
    party: PartyId,
    wallet: WalletId,
    approval: ApprovalId,
    hash: [u8; 32],
}

fn closed() -> Fault {
    MovementError::ApprovalInvalid.into()
}

impl Engine {
    /// The same engine that can send money to a phone number without a wallet.
    #[must_use]
    pub fn with_claims(mut self, claims: std::sync::Arc<dyn Claims>) -> Self {
        self.claims = Some(claims);
        self
    }

    pub(crate) async fn opened(
        &self,
        tx: &mut Tx<'_>,
        id: MovementId,
        now: i64,
    ) -> Result<(), Fault> {
        let asked = (row(id.to_bytes()), now);
        match tx.optional::<OpenClaim>(asked).await? {
            Some((Some(_),)) => Ok(()),
            _ => Err(Fault::Damaged("claim")),
        }
    }

    /// The event of money that now waits.
    pub(crate) async fn announce_claim(
        &self,
        tx: &mut Tx<'_>,
        stored: &Stored,
    ) -> Result<(), Fault> {
        let claim = stored.claim.ok_or(Fault::Damaged("claim"))?;
        publish_waiting(tx, stored, "claim", claim.until_ms).await?;
        self.point()
    }

    /// `movement.DecideApproval` with `claim`: the claimant takes the money into their wallet
    /// with their approval of exactly the content of the claim.
    ///
    /// # Errors
    /// `NotFound` for who is not the claimant, `ApprovalInvalid` for the sender, other
    /// content or another wallet, and once nothing waits; `DestinationNotUsable` for a
    /// wallet that may not receive.
    pub(crate) async fn claim(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::DecideApproval>,
        request: &DecideApprovalRequest,
    ) -> Result<DecideApprovalResponse, Fault> {
        let customer = Customer::of(admitted)?;
        let MovementWaiting::MovementId(id) = request.waiting else {
            return Err(MovementError::TypeNotAvailable.into());
        };
        if request.decision != MovementDecision::Claim || !request.evidence.is_empty() {
            return Err(Fault::invalid("evidence"));
        }
        let wallet = request.wallet_id.ok_or(Fault::invalid("wallet_id"))?;
        admitted
            .demand(&[Approval::Approve])
            .map_err(Fault::General)?;
        let approved = proof(admitted)?;
        if approved.act != "payment_claim" {
            return Err(closed());
        }
        let taking = Taking {
            party: customer.party,
            wallet,
            approval: approved.id,
            hash: approved.hash,
        };
        let me = taking.party;
        // What has ended before now counts, also for the sender's own approval (IDN-054).
        if !self.learn_ends(ctx).await? {
            return Err(Fault::EndsUnknown);
        }
        self.take(ctx, id, taking)
            .await
            .map_err(|fault| match fault {
                Fault::Unresolved => Fault::Unsettled(id, Box::new(Fault::Unresolved)),
                other => other,
            })?;
        // The ledger answers a repeated journal as before: only its claimant reads it.
        if self.read_claim(ctx, id).await?.destination_party != me {
            return Err(Fault::General(GeneralError::NotFound));
        }
        let mut movement = self.movement(ctx, id).await?;
        movement.note_ref = None;
        movement.total = None;
        movement.charges = Vec::new();
        movement.initiator.device_id = None;
        Ok(DecideApprovalResponse {
            movement: Some(movement),
            mandate: None,
        })
    }

    async fn take(&self, ctx: &mut Context, id: MovementId, taking: Taking) -> Result<(), Fault> {
        let stored = self.read_claim(ctx, id).await?;
        if stored.movement.state != MovementState::AwaitingApproval {
            // A stranger learns nothing; the claimant learns that nothing waits.
            return Err(if stored.destination_party == taking.party {
                closed()
            } else {
                Fault::General(GeneralError::NotFound)
            });
        }
        let mut to_claimant = stored.clone();
        to_claimant.destination = row(taking.wallet.to_bytes());
        let request =
            self.claim_post(&stored, lines(definition_of(&stored)?, &to_claimant, None)?)?;
        self.book_claim(ctx, &stored, request, Act::Claim(taking))
            .await
    }

    async fn read_claim(&self, ctx: &mut Context, id: MovementId) -> Result<Stored, Fault> {
        let stored = ctx
            .transaction_boxed(Cause::operation("movement.Get"), |tx| {
                Box::pin(async move { load(tx, id).await })
            })
            .await?;
        stored
            .filter(|stored| stored.claim.is_some())
            .ok_or(Fault::General(GeneralError::NotFound))
    }

    fn claim_post(&self, stored: &Stored, lines: Vec<ProviderLine>) -> Result<PostRequest, Fault> {
        let now = self.parts.clock.now();
        let value_date = self
            .parts
            .zone
            .business_date(now, self.parts.closing)
            .map_err(|_| Fault::Damaged("instant"))?;
        Ok(PostRequest {
            movement_id: stored.movement.movement_id,
            r#type: stored.movement.movement_type.clone(),
            lines,
            value_date,
            approved_by: Vec::new(),
        })
    }

    async fn book_claim(
        &self,
        ctx: &mut Context,
        stored: &Stored,
        request: PostRequest,
        act: Act,
    ) -> Result<(), Fault> {
        use wallets::provider::FirstThenBook;
        let id = stored.movement.movement_id;
        let hash = match &act {
            Act::Claim(taking) => taking.hash,
            _ => stored.approval_hash,
        };
        let booking = self.booking(id, act, (ProofClass::Person, Digest::new(hash)));
        let admitted = self.call_of(stored, None, Vec::<KeptApproval>::new(), CLAIMED)?;
        let posted = self
            .parts
            .provider
            .post_after(ctx, &admitted, request, &booking, &booking)
            .await;
        let Err(halt) = posted else {
            return Ok(());
        };
        let stopped = booking.stopped.into_inner();
        match (stopped.unwrap_or_else(PoisonError::into_inner), halt.pass()) {
            (Some(Stopped::Closed), _) => Err(closed()),
            (Some(Stopped::Failed(fault)), _) => Err(*fault),
            (_, kit_contract::Halted::Refused(refused)) => Err(Fault::Booking(Box::new(refused))),
            (_, kit_contract::Halted::Unknown(_)) => Err(Fault::Unresolved),
        }
    }

    /// The first part of a claim, in the transaction of its journal: every check, then the
    /// claimant is recorded and the movement is completed.
    pub(crate) async fn claimed(
        &self,
        tx: &mut Tx<'_>,
        id: MovementId,
        taking: &Taking,
    ) -> Result<bool, Fault> {
        use MovementState::{Authorised, AwaitingApproval, Checking, Completed};
        let ids = [row(id.to_bytes())];
        tx.lock::<LockMovement>(&ids).await?;
        let stored = load(tx, id).await?.ok_or(Fault::Damaged("movement"))?;
        let claim = stored.claim.ok_or(Fault::Damaged("claim"))?;
        let number = OutsideAccountId::from_bytes(*stored.destination.as_bytes());
        let number = number.map_err(|_| Fault::Damaged("account"))?;
        if taking.party == stored.party {
            return Err(closed());
        }
        let claims = self.claims.as_ref();
        let claims = claims.ok_or(MovementError::TypeNotAvailable)?;
        // A stranger learns nothing, not even whether the money still waits.
        if !claims.claimant(tx, id, number, taking.party).await? {
            return Err(Fault::General(GeneralError::NotFound));
        }
        let now = self.now();
        if stored.movement.state != AwaitingApproval || now >= claim.until_ms {
            return Err(closed());
        }
        self.live(tx, id).await?;
        self.receives(tx, &stored, claim.until_ms, taking).await?;
        let asked = (
            row(id.to_bytes()),
            &*taking.party.to_string(),
            row(taking.wallet.to_bytes()),
            row(taking.approval.to_bytes()),
            Digest::new(taking.hash),
            now,
        );
        let recorded = tx.optional::<AcceptClaim>(asked).await?;
        if recorded.as_ref().map(|(answer,)| answer.as_str()) != Some("recorded") {
            return Err(closed());
        }
        self.point()?;
        step(tx, id, (AwaitingApproval, Checking), None, now).await?;
        step(tx, id, (Checking, Authorised), None, now).await?;
        step(tx, id, (Authorised, Completed), None, now).await?;
        self.point()?;
        self.parts.pricing.confirm_limits(tx, id).await?;
        self.point()?;
        Ok(true)
    }

    /// The wallet of the claimant may receive this money, and the approval is of exactly it.
    async fn receives(
        &self,
        tx: &mut Tx<'_>,
        stored: &Stored,
        until_ms: i64,
        taking: &Taking,
    ) -> Result<(), Fault> {
        let unusable = || Fault::from(MovementError::DestinationNotUsable);
        let balance = self.held(tx, taking.party, taking.wallet, false).await?;
        let to = self.parts.directory.wallet(tx, taking.wallet).await?;
        let to = to
            .filter(|to| to.owner == taking.party)
            .ok_or_else(unusable)?;
        let amount: Money = stored.movement.received;
        self.may_hold(tx, stored, &to, taking.wallet).await?;
        if balance.currency() != amount.currency() {
            return Err(unusable());
        }
        if !is_name(&to.name) || !is_name(&to.number) {
            return Err(Fault::Damaged("name"));
        }
        let until = Instant::from_unix_millis(until_ms).map_err(|_| Fault::Damaged("instant"))?;
        let content = canonical(&Payment {
            act: "payment_claim",
            quote: &stored.movement.movement_id.to_string(),
            until: &until.to_string(),
            amount,
            to_account: &to.number,
            to_name: &to.name,
            charges: Money::new(amount.currency(), 0),
            total: amount,
            exchange: None,
        });
        if !self.confirmed(tx, &content, taking.hash).await? {
            return Err(closed());
        }
        self.screening(tx, stored)
            .await
            .and_then(|screened| match screened {
                crate::Screened::Clear => Ok(()),
                _ => Err(MovementError::RefusedForSafety { reference: None }.into()),
            })
    }

    /// The limits of the claimant's side, such as the largest balance, at this moment. Nothing
    /// is counted: the reservation of the sender has no receiver.
    async fn may_hold(
        &self,
        tx: &mut Tx<'_>,
        stored: &Stored,
        to: &WalletFacts,
        wallet: WalletId,
    ) -> Result<(), Fault> {
        let movement = &stored.movement;
        let rules = self
            .parts
            .configuration
            .rules(CLAIM, movement.amount.currency())
            .ok_or(MovementError::TypeNotAvailable)?;
        let named = pricing_code(CLAIM)?;
        let mut side = to.limits.clone();
        side.facts = in_app(side.facts, named.clone())?;
        let amount = movement.received.require_positive()?;
        let request = LimitRequest {
            movement_type: named,
            at: self.parts.clock.now(),
            sent: amount,
            received: amount,
            source: None,
            receiver: Some(side),
            receiver_approves: true,
            counterparty: None,
            fulfilled: std::collections::BTreeSet::new(),
            free: None,
        };
        let balance = self.parts.wallets.balance(tx, wallet).await?.booked;
        let verdict = self
            .parts
            .pricing
            .check_limits(tx, &rules.limits, &rules.rates, &request, Some(balance))
            .await?;
        match verdict.refusal {
            Some(refusal) => {
                Err(PricingError::from(PricingRefusal::Limit(Box::new(refusal))).into())
            }
            None => Ok(()),
        }
    }

    /// Mirrors the reservation of money that nobody has claimed: `cancelled` by this person,
    /// or `expired`. The charges come back as the fee rule of the quote says.
    pub(crate) async fn close_claim(
        &self,
        ctx: &mut Context,
        stored: &Stored,
        by: Option<EntityRef>,
    ) -> Result<(), Fault> {
        let claim = stored.claim.ok_or(Fault::Damaged("claim"))?;
        let known = definition_of(stored)?;
        let reserved = Definition {
            postings: known.reserve,
            ..*known
        };
        let mut back = stored.clone();
        if !claim.give_back {
            let zero = Money::new(stored.fee.currency(), 0);
            back.fee = zero;
            back.tax = zero;
            back.movement.total = Some(back.movement.amount);
        }
        let mut mirrored = lines(&reserved, &back, None)?;
        for line in &mut mirrored {
            line.side = match line.side {
                LedgerSide::Debit => LedgerSide::Credit,
                LedgerSide::Credit => LedgerSide::Debit,
            };
        }
        let request = self.claim_post(stored, mirrored)?;
        self.book_claim(ctx, stored, request, Act::Unclaimed(by))
            .await
    }

    /// The first part of the mirror. False if the money does not wait any more.
    pub(crate) async fn unclaimed(
        &self,
        tx: &mut Tx<'_>,
        id: MovementId,
        cancelled: bool,
    ) -> Result<bool, Fault> {
        use MovementState::{AwaitingApproval, Cancelled, Expired};
        let ids = [row(id.to_bytes())];
        let states = tx.lock::<LockMovement>(&ids).await?;
        let state = states.into_iter().find_map(|(state,)| state);
        if state.as_deref() != Some(AwaitingApproval.code()) {
            return Ok(false);
        }
        let stored = load(tx, id).await?.ok_or(Fault::Damaged("movement"))?;
        let until = stored.claim.ok_or(Fault::Damaged("claim"))?.until_ms;
        let now = self.now();
        if !cancelled && now < until {
            return Ok(false);
        }
        self.point()?;
        let to = if cancelled { Cancelled } else { Expired };
        step(tx, id, (AwaitingApproval, to), None, now).await?;
        self.point()?;
        self.parts.pricing.release_limits(tx, id).await?;
        self.point()?;
        Ok(true)
    }

    /// The last part of the mirror: the event.
    pub(crate) async fn gave_up(
        &self,
        tx: &mut Tx<'_>,
        id: MovementId,
        by: Option<EntityRef>,
    ) -> Result<(), Fault> {
        let done = load(tx, id).await?.ok_or(Fault::Damaged("movement"))?;
        publish_ended(tx, &done, by).await?;
        self.point()
    }

    /// Ends every claim whose lifetime has passed, `page` at a time.
    pub(crate) async fn end_claims(&self, ctx: &mut Context, page: u16) -> Result<(), Fault> {
        let (mut after, mut last, mut first) = (i64::MIN, row([0; 16]), None);
        loop {
            let asked = (self.now(), i64::from(page.max(1)), after, last);
            let due = ctx
                .read_boxed(|rx| Box::pin(rx.all::<ClaimsDue>(asked)))
                .await?;
            let Some(&(id, until)) = due.last() else {
                break;
            };
            (after, last) = (until, id);
            for (id, _) in due {
                first = first.or(self.end_claim(ctx, id).await.err());
            }
        }
        first.map_or(Ok(()), Err)
    }

    async fn end_claim(&self, ctx: &mut Context, id: RowId) -> Result<(), Fault> {
        let id = MovementId::from_bytes(*id.as_bytes()).map_err(|_| Fault::Damaged("movement"))?;
        let stored = self.read_claim(ctx, id).await?;
        self.whole(ctx, id).await?;
        match self.close_claim(ctx, &stored, None).await {
            // A claim or a cancellation has won.
            Err(fault) => {
                let now = self.read_claim(ctx, id).await?.movement.state;
                if now == MovementState::AwaitingApproval {
                    Err(fault)
                } else {
                    Ok(())
                }
            }
            Ok(()) => Ok(()),
        }
    }
}
