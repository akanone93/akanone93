// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Services that an outlet gives a customer with the customer's payer code (AGT-083, AGT-084).

use kit_contract::{Admitted, Principal, Token};
use kit_db::{At, Cause, Context};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::PartyId;

use crate::change::change;
use crate::core::{Need, Outlet, Use, person, tell};
use crate::fault::{CHANGED, Fault};
use crate::once::Once;
use crate::queries::{CardOf, HandOutCard, Signal};
use crate::{
    AgentCardHandedOut, AgentError, AgentEvent, AgentFix, AgentModule, Customer, CustomerBy, Kind,
    Outside, PrintBalanceRequest, PrintBalanceResponse, RecordCardHandoutRequest,
    RecordCardHandoutResponse, op,
};

impl<O: Outside> AgentModule<O> {
    /// The outlet serves this kind of help now, for a person with the right `assist`.
    async fn helping(
        &self,
        ctx: &mut Context,
        principal: &Principal,
        outlet: &Outlet,
        fix: &AgentFix,
        kind: Kind,
    ) -> Result<(), Fault> {
        let values = self.values().await?;
        self.on_duty(ctx, principal, outlet).await?;
        self.serving(ctx, principal, outlet, fix, &values).await?;
        if outlet.lapsed {
            return Err(AgentError::TrainingRequired.into());
        }
        self.offers(ctx, outlet, kind, &values).await
    }

    /// Uses the customer's payer code once. A wrong code is counted for supervision here, a
    /// right one with the change it approved, so that a repeat does not count it twice.
    async fn confirmed_by(
        &self,
        ctx: &mut Context,
        outlet: &Outlet,
        reference: &str,
        customer: PartyId,
        code: &Token,
    ) -> Result<(), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "agent.PayerCode",
            "use",
            Moment::BeforeSending,
        ));
        if self
            .outside
            .use_payer_code(reference, customer, code)
            .await?
        {
            return Ok(());
        }
        self.signal(ctx, "code_failed", &outlet.id.to_string())
            .await?;
        Err(GeneralError::ApprovalRequired.into())
    }

    /// Notes what supervision counts, in a transaction of its own: the refusal stays.
    pub(crate) async fn signal(
        &self,
        ctx: &mut Context,
        kind: &'static str,
        outlet: &str,
    ) -> Result<(), Fault> {
        let now = At(self.clock.now());
        self.boundaries
            .step_boundary(Boundary::new("agent.Signal", "store", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation("agent.Signal"), |tx| {
            Box::pin(async move {
                Ok::<_, Fault>(tx.run::<Signal>((kind, outlet, now)).await.map(|_| ())?)
            })
        })
        .await
    }

    async fn helped(
        &self,
        ctx: &mut Context,
        principal: &Principal,
        phone: &kit_contract::PersonalText,
    ) -> Result<Customer, Fault> {
        let values = self.values().await?;
        let by = CustomerBy::Phone(phone.reveal_for(&Use));
        self.find_customer(ctx, person(principal)?, by, &values)
            .await
    }

    pub(crate) async fn print_balance_of(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::PrintBalance>,
        r: PrintBalanceRequest,
    ) -> Result<PrintBalanceResponse, Fault> {
        let principal = admitted.principal();
        let outlet = self
            .outlet_for(ctx, principal, r.outlet_id, Need::Right("assist"))
            .await?;
        let once = Once::of(admitted, &r)?;
        if let Some(found) = once.known(ctx).await? {
            return Ok(found);
        }
        self.helping(ctx, principal, &outlet, &r.fix, Kind::BalancePrint)
            .await?;
        let customer = self.helped(ctx, principal, &r.customer_phone).await?;
        let reference = once.reference(customer.party);
        self.confirmed_by(ctx, &outlet, &reference, customer.party, &r.payer_code)
            .await?;
        self.boundaries.step_boundary(Boundary::new(
            "agent.PrintBalance",
            "send",
            Moment::BeforeSending,
        ));
        let sent = self
            .outside
            .send_balance(&reference, customer.party, outlet.id)
            .await?;
        if !sent {
            return Err(GeneralError::NotAllowed.into());
        }
        let (id, now) = (outlet.id.to_string(), At(self.clock.now()));
        let id = &*id;
        change!(self, ctx, once, "agent.PrintBalance", tx => {
            tx.run::<Signal>(("code_ok", id, now)).await?;
            PrintBalanceResponse { sent: true }
        })
    }

    pub(crate) async fn card_handout_of(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::RecordCardHandout>,
        r: RecordCardHandoutRequest,
    ) -> Result<RecordCardHandoutResponse, Fault> {
        let principal = admitted.principal();
        let outlet = self
            .outlet_for(ctx, principal, r.outlet_id, Need::Right("assist"))
            .await?;
        let once = Once::of(admitted, &r)?;
        if let Some(found) = once.known(ctx).await? {
            return Ok(found);
        }
        self.helping(ctx, principal, &outlet, &r.fix, Kind::CardHandout)
            .await?;
        // Asked first, so that a code is not used up for an envelope that is gone.
        let envelope = r.envelope_number.as_str();
        let gone = ctx
            .read_boxed(|tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.optional::<CardOf>((envelope,)).await?) })
            })
            .await?;
        if gone.is_some() {
            return Err(CHANGED);
        }
        let customer = self.helped(ctx, principal, &r.customer_phone).await?;
        let actor = person(principal)?;
        if customer.party == actor {
            return Err(AgentError::SelfDealing.into());
        }
        let reference = once.reference(customer.party);
        self.confirmed_by(ctx, &outlet, &reference, customer.party, &r.payer_code)
            .await?;
        let now = self.clock.now();
        let (id, actor, party) = (
            r.outlet_id.to_string(),
            actor.to_string(),
            customer.party.to_string(),
        );
        let (id, actor, party, outlet_id) = (&*id, &*actor, &*party, r.outlet_id);
        let handed_to = customer.party;
        change!(self, ctx, once, "agent.RecordCardHandout", tx => {
            let params = (envelope, id, actor, party, At(now));
            tx.optional::<HandOutCard>(params).await?.ok_or(CHANGED)?;
            tx.run::<Signal>(("code_ok", id, At(now))).await?;
            let event = AgentCardHandedOut { party_id: handed_to, outlet_id };
            tell(tx, id, AgentEvent::CardHandedOut(event)).await?;
            RecordCardHandoutResponse { handed_out_at: now }
        })
    }
}
