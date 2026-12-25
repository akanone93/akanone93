// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One effect for each key of a caller and a changing operation. A repeat gets the first
//! answer, another content under the key is refused. Answers that hold the content of a
//! message are not kept; for those a repeat is answered by the operation itself.

use core::time::Duration;

use kit_contract::{Admitted, Declared, Wire};
use kit_db::{Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};

use crate::fault::Fault;
use crate::module::ConnectorModule;
use crate::queries::{KeepAnswer, ReleaseKey, TakeKey};
use crate::records::row;
use crate::registry::read_json;

/// The shortest and the longest time for which an operation with steps outside holds its key.
const HOLD: (i64, i64) = (1_000, 120_000);

/// The key of a change made in the transaction of the caller. A repeat ends the operation
/// with the first answer.
macro_rules! taken {
    ($module:ident, $tx:ident, $admitted:ident, $request:ident) => {{
        let once = $module.once($admitted, &$request).map_err(refusal)?;
        if let Some(kept) = once.kept($tx).await.map_err(refusal)? {
            return Ok(kept);
        }
        once
    }};
}

/// The same for an operation with steps outside.
macro_rules! held {
    ($module:ident, $ctx:ident, $admitted:ident, $request:ident) => {{
        let once = $module.once($admitted, &$request).map_err(halt)?;
        let begun = $module.begun($ctx, $admitted, &once).await;
        if let Some(kept) = begun.map_err(halt)? {
            return Ok(kept);
        }
        once
    }};
}

pub(crate) use {held, taken};

/// A change asked for under a key.
#[derive(Clone)]
pub(crate) struct Once {
    caller: String,
    operation: &'static str,
    key: RowId,
    mark: String,
}

/// What stands under the key.
enum Under {
    Nothing,
    First(Option<String>),
}

impl Once {
    async fn take(&self, tx: &mut Tx<'_>, hold: Option<i64>) -> Result<Under, Fault> {
        let params = (&*self.caller, self.operation, self.key, &*self.mark, hold);
        let found = tx.optional::<TakeKey>(params).await?;
        let (outcome, answer) = found.ok_or(Fault::Damaged)?;
        match outcome.as_str() {
            "NEW" => Ok(Under::Nothing),
            "SAME" => Ok(Under::First(answer)),
            "KEY_REUSED" => Err(GeneralError::KeyReused.into()),
            "RUNNING" => Err(GeneralError::StillRunning {
                after: Duration::from_secs(1),
            }
            .into()),
            _ => Err(Fault::Damaged),
        }
    }

    /// The first answer of a repeat. Until the transaction ends, nobody else uses the key.
    pub(crate) async fn kept<A: Wire>(&self, tx: &mut Tx<'_>) -> Result<Option<A>, Fault> {
        match self.take(tx, None).await? {
            Under::First(Some(text)) => read_json(&text).map(Some),
            Under::First(None) | Under::Nothing => Ok(None),
        }
    }

    /// Stores the first answer, or only that the request was carried out.
    pub(crate) async fn keep<A: Wire>(
        &self,
        tx: &mut Tx<'_>,
        answer: Option<&A>,
    ) -> Result<(), Fault> {
        let text = answer.map(|a| a.write().to_string());
        let params = (
            &*self.caller,
            self.operation,
            self.key,
            &*self.mark,
            text.as_deref(),
        );
        tx.optional::<KeepAnswer>(params).await?;
        Ok(())
    }
}

impl ConnectorModule {
    /// The key of a call and the keyed mark of its whole request.
    pub(crate) fn once<O: Declared>(
        &self,
        admitted: &Admitted<O>,
        request: &impl Wire,
    ) -> Result<Once, Fault> {
        let principal = admitted.principal();
        let key = admitted.key().ok_or(Fault::invalid("key"))?;
        let content = request.write().to_string();
        Ok(Once {
            caller: format!("{}:{}", principal.caller().word(), principal.name()),
            operation: O::OPERATION.name,
            key: row(key.as_str())?,
            mark: self.content_hash([content.as_str()].into_iter()),
        })
    }

    /// Takes the key of an operation with steps outside, or gives its first answer.
    pub(crate) async fn begun<O: Declared, A: Wire + Send>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<O>,
        once: &Once,
    ) -> Result<Option<A>, Fault> {
        let now = self.0.clock.now().unix_millis();
        let left = admitted.deadline().unix_millis().saturating_sub(now);
        let hold = Some(left.clamp(HOLD.0, HOLD.1));
        let step = Boundary::new("connector.Once", "take", Moment::BeforeChange);
        self.0.boundaries.step_boundary(step);
        let taken = ctx.transaction_boxed(Cause::operation(O::OPERATION.full_name), |tx| {
            Box::pin(async move {
                match once.take(tx, hold).await? {
                    Under::First(Some(text)) => read_json(&text).map(Some),
                    Under::First(None) | Under::Nothing => Ok::<_, Fault>(None),
                }
            })
        });
        taken.await
    }

    /// Keeps the first answer of an operation with steps outside, or frees its key after an
    /// end without one. A fault here leaves the key held for a short time and changes nothing
    /// of what was done.
    pub(crate) async fn ended<A: Wire + Sync>(
        &self,
        ctx: &mut Context,
        once: &Once,
        answer: Option<&A>,
        keep: bool,
    ) {
        let step = Boundary::new("connector.Once", "keep", Moment::BeforeStoring);
        self.0.boundaries.step_boundary(step);
        let noted = ctx.transaction_boxed(Cause::operation("connector.KeepAnswer"), |tx| {
            Box::pin(async move {
                if let Some(answer) = answer {
                    return once.keep(tx, keep.then_some(answer)).await;
                }
                let params = (&*once.caller, once.operation, once.key);
                tx.optional::<ReleaseKey>(params).await?;
                Ok::<_, Fault>(())
            })
        });
        // The result of the work stands whatever happens here.
        noted.await.ok();
    }
}
