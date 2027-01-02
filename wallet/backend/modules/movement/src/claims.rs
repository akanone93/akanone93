// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Money for a phone number without a wallet (MOV-100, MOV-102, TRF-024 to TRF-026). The
//! reservation is a journal to `2050`; the claimant takes it with one more, or the end of the
//! lifetime and a cancellation mirror the first. The row of the movement decides.

use std::sync::PoisonError;

use kit_contract::{Admitted, Approval, KeptApproval};
use kit_db::{Cause, Context, DbError, Digest, ProofClass, RowId, Tx, Work};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{ApprovalId, Instant, MovementId, OutsideAccountId, PartyId, WalletId};
use kit_money::Money;
use pricing_limits::{LimitRequest, PricingFault, PricingRefusal, Reserved};
use wallets::provider::{PostRequest, ProviderLine};

use crate::asked::claim_content;
use crate::booking::{Act, CLAIMED, Stopped};
use crate::content::is_name;
use crate::engine::{CLAIM, Customer, Fault, row};
use crate::events_out::publish_waiting;
use crate::journal::{definition_of, lines};
use crate::ports::WalletFacts;
use crate::price::{pricing_code, seated};
use crate::process::step;
use crate::queries::{AcceptClaim, LockMovement, OpenClaim};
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

    /// The claims that are offered to this person now, each with the wallet of theirs that
    /// would get the money. None unless this says so.
    fn offered<'t>(
        &'t self,
        _: &'t mut Tx<'_>,
        _person: PartyId,
    ) -> Work<'t, Vec<(MovementId, WalletId)>, DbError> {
        Box::pin(async { Ok(Vec::new()) })
    }
}

/// What one claimant says.
#[derive(Clone)]
pub(crate) struct Taking {
    party: PartyId,
    wallet: WalletId,
    approval: ApprovalId,
    hash: [u8; 32],
    session: RowId,
    phone_key: String,
    /// Under which the limits of the claimant are counted.
    limits: MovementId,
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
            session: row(customer.session.to_bytes()),
            phone_key: customer.phone_key,
            limits: MovementId::new(&*self.parts.clock, &*self.parts.random),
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
            .await?;
        // The money has moved. A failure here leaves the reservation, which counts the same,
        // and the job confirms it.
        drop(self.settle_claim(ctx, id).await);
        Ok(())
    }

    pub(crate) async fn read_claim(
        &self,
        ctx: &mut Context,
        id: MovementId,
    ) -> Result<Stored, Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "movement.Get",
            "read_claim",
            Moment::BeforeChange,
        ));
        let stored = ctx
            .transaction_boxed(Cause::operation("movement.Get"), |tx| {
                Box::pin(async move { load(tx, id).await })
            })
            .await?;
        stored
            .filter(|stored| stored.claim.is_some())
            .ok_or(Fault::General(GeneralError::NotFound))
    }

    pub(crate) fn claim_post(
        &self,
        stored: &Stored,
        lines: Vec<ProviderLine>,
    ) -> Result<PostRequest, Fault> {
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

    pub(crate) async fn book_claim(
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
        let to = self.parts.directory.wallet(tx, taking.wallet).await?;
        let to = to
            .filter(|to| to.owner == taking.party)
            .ok_or(MovementError::DestinationNotUsable)?;
        // Counters are locked before any wallet; a refusal below takes them back.
        self.counts(tx, &stored, &to, taking).await?;
        self.receives(tx, &stored, &to, (claim.until_ms, taking))
            .await?;
        let asked = (
            row(id.to_bytes()),
            &*taking.party.to_string(),
            row(taking.wallet.to_bytes()),
            row(taking.approval.to_bytes()),
            Digest::new(taking.hash),
            now,
            taking.session,
            &*taking.phone_key,
            row(taking.limits.to_bytes()),
        );
        let recorded = tx.optional::<AcceptClaim>(asked).await?;
        if recorded.as_ref().map(|(answer,)| answer.as_str()) != Some("recorded") {
            return Err(closed());
        }
        // Now the claimant is a confirmer as well.
        self.live(tx, id).await?;
        self.point()?;
        step(tx, id, (AwaitingApproval, Checking), None, now).await?;
        step(tx, id, (Checking, Authorised), None, now).await?;
        step(tx, id, (Authorised, Completed), None, now).await?;
        self.point()?;
        Ok(true)
    }

    /// The wallet of the claimant may receive this money, and the approval is of exactly it.
    async fn receives(
        &self,
        tx: &mut Tx<'_>,
        stored: &Stored,
        to: &WalletFacts,
        (until_ms, taking): (i64, &Taking),
    ) -> Result<(), Fault> {
        let unusable = || Fault::from(MovementError::DestinationNotUsable);
        let balance = self.held(tx, taking.party, taking.wallet, false).await?;
        let amount: Money = stored.movement.received;
        if balance.currency() != amount.currency() {
            return Err(unusable());
        }
        if !is_name(&to.name) || !is_name(&to.number) {
            return Err(Fault::Damaged("name"));
        }
        let until = Instant::from_unix_millis(until_ms).map_err(|_| Fault::Damaged("instant"))?;
        let (content, _) = claim_content(stored, to, until)?;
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

    /// The limits of the claimant's side, such as the largest balance and the money received in
    /// a period: judged and counted in the transaction of the claim.
    async fn counts(
        &self,
        tx: &mut Tx<'_>,
        stored: &Stored,
        to: &WalletFacts,
        taking: &Taking,
    ) -> Result<(), Fault> {
        let movement = &stored.movement;
        let rules = self
            .parts
            .configuration
            .rules(CLAIM, movement.amount.currency())
            .ok_or(MovementError::TypeNotAvailable)?;
        let named = pricing_code(CLAIM)?;
        let mut side = to.limits.clone();
        side.facts = seated(side.facts, named.clone(), None)?;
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
        let pricing = &self.parts.pricing;
        let locked = pricing
            .lock_limits(tx, &rules.limits, &rules.rates, request)
            .await?;
        let balance = if locked.needs_balance() {
            Some(self.parts.wallets.balance(tx, taking.wallet).await?.booked)
        } else {
            None
        };
        let reserved = pricing
            .reserve_limits(tx, &rules.rates, locked, taking.limits, balance)
            .await?;
        match reserved {
            Reserved::Yes => Ok(pricing.confirm_limits(tx, taking.limits).await?),
            Reserved::No(verdict) => Err(match verdict.refusal {
                Some(refusal) => {
                    PricingFault::from(PricingRefusal::Limit(Box::new(refusal))).into()
                }
                None => closed(),
            }),
        }
    }
}
