// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the worker does with uploaded mandates (BUS-084): it waits for the yes of the payer
//! where the network can ask, and tells the payer of what holds.

use kit_db::{Cause, Context};
use kit_flow::{Boundary, Moment};
use kit_ids::{CalendarDate, PartyId};
use kit_money::{Currency, Money};
use serde_json::Value;

use crate::fault::aside;
use crate::module::said;
use crate::orders::parsed;
use crate::queries::{MandateTold, MandatesDue, SettleMandate};
use crate::{AskedMandate, BusinessModule, Fault, PayerSays};

const FLOW: &str = "business.mandates";

/// One upload with something left to do.
struct Due {
    company: PartyId,
    payer: Option<PartyId>,
    active: bool,
    mandate: AskedMandate,
}

fn due(one: &Value) -> Option<Due> {
    let currency = Currency::parse(said(one, "currency")).ok()?;
    let payer = match one.get("payer").and_then(Value::as_str) {
        Some(payer) => Some(PartyId::parse(payer).ok()?),
        None => None,
    };
    Some(Due {
        company: PartyId::parse(said(one, "company")).ok()?,
        payer,
        active: said(one, "state") == "active",
        mandate: AskedMandate {
            id: said(one, "id").to_owned(),
            payer: said(one, "account").to_owned(),
            reference: said(one, "reference").to_owned(),
            largest: Money::new(currency, one.get("largest").and_then(Value::as_i64)?),
            signed_on: CalendarDate::parse(said(one, "signed_on")).ok()?,
        },
    })
}

impl BusinessModule {
    /// The work of the worker on uploaded mandates.
    ///
    /// # Errors
    /// The database, or a part that does not answer; it is asked again at the next run.
    pub async fn run_mandates(&self, ctx: &mut Context) -> Result<(), Fault> {
        self.boundaries
            .step_boundary(Boundary::new(FLOW, "list", Moment::BeforeChange));
        let row = ctx
            .transaction_boxed(Cause::operation(FLOW), |tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.optional::<MandatesDue>((100,)).await?) })
            })
            .await?;
        let all = parsed(&row.ok_or(Fault::Damaged("answer"))?.0)?;
        let mut first = None;
        for one in all.as_array().into_iter().flatten() {
            let done = match due(one) {
                Some(one) if one.active => self.tell_of(ctx, &one).await,
                Some(one) => self.settle(ctx, &one).await,
                None => Err(Fault::Damaged("mandate")),
            };
            aside(&mut first, done)?;
        }
        first.map_or(Ok(()), Err)
    }

    /// No answer and an open question leave the mandate where it is: it does not hold.
    async fn settle(&self, ctx: &mut Context, one: &Due) -> Result<(), Fault> {
        let days = i32::from(self.debit_terms(one.company).await?.mandate_days);
        self.boundaries
            .step_boundary(Boundary::new(FLOW, "ask", Moment::BeforeSending));
        let says = self.debits.ask_payer(one.company, &one.mandate).await?;
        let yes = match says {
            PayerSays::Waiting => return Ok(()),
            PayerSays::NotAsked | PayerSays::Yes => true,
            PayerSays::No => false,
        };
        self.boundaries
            .step_boundary(Boundary::new(FLOW, "settle", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(FLOW), |tx| {
            Box::pin(async move {
                let params = (&*one.mandate.id, yes, days);
                tx.optional::<SettleMandate>(params).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    async fn tell_of(&self, ctx: &mut Context, one: &Due) -> Result<(), Fault> {
        let payer = one.payer.ok_or(Fault::Damaged("payer"))?;
        self.boundaries
            .step_boundary(Boundary::new(FLOW, "tell", Moment::BeforeSending));
        self.debits
            .tell_payer(one.company, payer, &one.mandate)
            .await?;
        self.boundaries
            .step_boundary(Boundary::new(FLOW, "told", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(FLOW), |tx| {
            Box::pin(async move {
                tx.optional::<MandateTold>((&*one.mandate.id,)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }
}
