// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One effect for each key of a caller and an operation.

use kit_contract::{Admitted, Declared, Wire};
use kit_db::{Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundaries, Boundary, Moment};

use crate::fault::{DAMAGED, Fault};
use crate::peers::Peers;
use crate::queries::{KeepAnswer, TakeKey};

/// A change asked for under a key: either its first answer, or the right to make it.
#[derive(Clone)]
pub(crate) struct Once {
    caller: String,
    operation: &'static str,
    key: RowId,
    mark: [u8; 32],
}

impl Once {
    /// `content` is the whole request; only its keyed mark is stored.
    pub(crate) fn new<P: Peers, O: Declared>(
        peers: &P,
        admitted: &Admitted<O>,
        content: &[u8],
    ) -> Result<Self, Fault> {
        let principal = admitted.principal();
        let invalid = || Fault::General(GeneralError::InvalidRequest { field: "key" });
        let key = admitted.key().ok_or_else(invalid)?;
        Ok(Self {
            caller: format!("{}:{}", principal.caller().word(), principal.name()),
            operation: O::OPERATION.name,
            key: row(&key.to_string()).ok_or_else(invalid)?,
            mark: peers.content_mark(content),
        })
    }

    /// `true` with the kept answer for a repeat. Until the transaction ends, nobody else
    /// can use the key.
    pub(crate) async fn first(&self, tx: &mut Tx<'_>) -> Result<(bool, Option<String>), Fault> {
        let params = (&*self.caller, self.operation, self.key, &self.mark[..]);
        let (outcome, answer) = tx.optional::<TakeKey>(params).await?.ok_or(DAMAGED)?;
        match outcome.as_str() {
            "NEW" => Ok((false, None)),
            "SAME" => Ok((true, answer)),
            "KEY_REUSED" => Err(Fault::General(GeneralError::KeyReused)),
            _ => Err(DAMAGED),
        }
    }

    /// Refuses a key that was used for other content, before anything else is looked at:
    /// what else the request would be refused for is not told under a used key.
    pub(crate) async fn check(
        &self,
        boundaries: &Boundaries,
        context: &mut Context,
        operation: &'static str,
    ) -> Result<(), Fault> {
        let boundary = Boundary::new("ops.Check", "store", Moment::BeforeChange);
        boundaries.step_boundary(boundary);
        context
            .transaction_boxed(Cause::operation(operation), |tx| {
                let once = self.clone();
                Box::pin(async move { once.first(tx).await.map(|_| ()) })
            })
            .await
    }

    /// The same key and content under a second name: it notes that a call has begun whose
    /// answer is not kept yet.
    pub(crate) fn begun(&self, name: &'static str) -> Self {
        Self {
            operation: name,
            ..self.clone()
        }
    }

    /// The key and the mark of a whole request.
    pub(crate) fn of<P: Peers, O: Declared>(
        peers: &P,
        admitted: &Admitted<O>,
        request: &impl Wire,
    ) -> Result<Self, Fault> {
        Self::new(peers, admitted, request.write().to_string().as_bytes())
    }

    /// The kept answer of a repeat, read into its type.
    pub(crate) async fn answer<A: Wire>(&self, tx: &mut Tx<'_>) -> Result<Option<A>, Fault> {
        let (_, kept) = self.first(tx).await?;
        kept.map(|text| {
            let value = serde_json::from_str(&text).map_err(|_| DAMAGED)?;
            A::accept(value).map_err(|_| DAMAGED)
        })
        .transpose()
    }

    /// Marks the key where no answer is kept; a repeat passes, other content does not.
    pub(crate) async fn mark_only(&self, tx: &mut Tx<'_>) -> Result<bool, Fault> {
        let repeat = self.first(tx).await?.0;
        if !repeat {
            self.keep(tx, None).await?;
        }
        Ok(repeat)
    }

    pub(crate) async fn keep(&self, tx: &mut Tx<'_>, answer: Option<&str>) -> Result<(), Fault> {
        let params = (
            &*self.caller,
            self.operation,
            self.key,
            &self.mark[..],
            answer,
        );
        tx.optional::<KeepAnswer>(params).await?;
        Ok(())
    }
}

/// The bytes of a UUID in its usual text form.
pub(crate) fn row(uuid: &str) -> Option<RowId> {
    let digits: String = uuid.chars().filter(|c| *c != '-').collect();
    let number = u128::from_str_radix(&digits, 16).ok()?;
    Some(RowId::new(number.to_be_bytes()))
}
