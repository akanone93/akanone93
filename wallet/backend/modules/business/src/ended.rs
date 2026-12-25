// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Tells the administrators of a change that ended without being applied (BUS-015, BUS-018).

use kit_contract::{Code, Wire};
use kit_db::{Cause, Context, Tx};
use kit_flow::{Boundary, Moment};
use serde_json::{Value, json};

use crate::module::{accept, account_id, said, tell};
use crate::orders::parsed;
use crate::queries::{TakeEnded, Untaken};
use crate::{BusinessChangeNotApplied, BusinessEvent, BusinessModule, Fault};

/// One event for each change of the list.
async fn announce(tx: &mut Tx<'_>, list: &str, reason: &str) -> Result<(), Fault> {
    let list = parsed(list)?;
    for change in list.as_array().into_iter().flatten() {
        let account = said(change, "account");
        let kind = said(change, "kind").to_ascii_uppercase();
        let event = BusinessChangeNotApplied {
            company_id: account_id(account)?,
            change_id: accept(json!(said(change, "change")))?,
            kind: accept(Value::String(format!("BUSINESS_CHANGE_KIND_{kind}")))?,
            reason_code: Code::accept(json!(reason)).map_err(|_| Fault::Damaged("reason"))?,
        };
        tell(tx, account, BusinessEvent::ChangeNotApplied(event)).await?;
    }
    Ok(())
}

/// The changes that were withdrawn and are not told yet.
pub(crate) async fn tell_withdrawn(tx: &mut Tx<'_>) -> Result<(), Fault> {
    let row = tx.optional::<TakeEnded>(()).await?;
    announce(tx, &row.ok_or(Fault::Damaged("answer"))?.0, "withdrawn").await
}

impl BusinessModule {
    /// The same in a transaction of its own, for those that a user who left took along.
    pub(crate) async fn run_withdrawn(&self, ctx: &mut Context) -> Result<(), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "business.work",
            "tell_withdrawn",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("business.work"), |tx| {
            Box::pin(async move { tell_withdrawn(tx).await })
        })
        .await
    }

    /// The guard did not take a change: the old version stays and the administrators hear it,
    /// once for each change.
    pub(crate) async fn tell_untaken(
        &self,
        ctx: &mut Context,
        change: &str,
        reason: &'static str,
    ) -> Result<(), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "business.DecideChange",
            "record_decision",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("business.DecideChange"), |tx| {
            Box::pin(async move {
                let row = tx.optional::<Untaken>((change,)).await?;
                announce(tx, &row.ok_or(Fault::Damaged("answer"))?.0, reason).await
            })
        })
        .await
    }
}
