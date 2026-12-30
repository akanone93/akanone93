// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The engine of movements has heard a result that contradicts a final state (`MOV-026`).

use kit_db::Context;
use kit_ids::{BusinessDate, MovementId};
use kit_money::Money;
use serde_json::{Value, json};

use crate::SettlementError;
use crate::fault::Fault;
use crate::module::SettlementModule;
use crate::ports::Outside;

/// What an external system says now about a movement that is final.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Contradicted {
    /// The movement; it stays as it is.
    pub movement: MovementId,
    /// The connector that says it, the source of its statements.
    pub source: String,
    /// The day on which it was heard.
    pub business_date: BusinessDate,
    /// The amount of the movement.
    pub amount: Money,
    /// Carried out, against `failed`; or not, against `completed`.
    pub carried_out: bool,
}

impl<O: Outside> SettlementModule<O> {
    /// Opens the exception `contradicts_final` of this movement and alerts staff. A repeat
    /// opens nothing more, also after people have decided about the first.
    ///
    /// # Errors
    /// `BatchState` if a part did not answer; then nothing is stored and it can be said again.
    pub async fn contradicted(
        &self,
        ctx: &mut Context,
        said: &Contradicted,
    ) -> Result<(), SettlementError> {
        match self.open_contradiction(ctx, said).await {
            Ok(_) => Ok(()),
            Err(Fault::Own(error)) => Err(error),
            Err(_) => Err(SettlementError::BatchState),
        }
    }

    async fn open_contradiction(
        &self,
        ctx: &mut Context,
        said: &Contradicted,
    ) -> Result<Value, Fault> {
        let date = said.business_date.to_string();
        let given = self.given(&self.day(&said.source, &date).await?);
        let ask = json!({"movementId": said.movement.to_string(), "source": said.source,
            "businessDate": date, "amount": said.amount.minor_units(),
            "currency": said.amount.currency().code(), "carriedOut": said.carried_out});
        let note = ("contradicted", &ask, &given);
        self.note(ctx, "settlement.Contradicted", note).await
    }
}
