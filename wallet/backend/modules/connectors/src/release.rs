// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A release of the configuration: all its connectors take effect in one step (`CNX-111`), and
//! one with open work is not retired (`CNX-112`).

use kit_contract::{Refusal, Value};
use kit_db::{Cause, Context, Tx};

use crate::fault::{Fault, refusal};
use crate::module::ConnectorModule;
use crate::queries::{AddHealth, DropOperations, OpenWork, PutOperations, PutRegistration, SetUse};
use crate::registry::{OperationSpec, Registration};
use crate::{ConnectorError, ConnectorUse};

impl ConnectorModule {
    /// Takes over a registration that the release of the configuration has put in force, with
    /// its use. A connector begins `prepared` and `closed`.
    ///
    /// # Errors
    /// As [`ConnectorModule::release`].
    pub async fn register(
        &self,
        ctx: &mut Context,
        registration: &Registration,
        r#use: ConnectorUse,
    ) -> Result<(), Refusal<ConnectorError>> {
        self.release(ctx, &[(registration.clone(), r#use)]).await
    }

    /// Takes over every registration of one release in one transaction: all or none.
    ///
    /// # Errors
    /// `WLT-1613` for a change of use that §3.1 does not draw, `WLT-1616` for a connector that
    /// is retired too early, and an unavailable database.
    pub async fn release(
        &self,
        ctx: &mut Context,
        connectors: &[(Registration, ConnectorUse)],
    ) -> Result<(), Refusal<ConnectorError>> {
        let mut ordered = connectors.to_vec();
        // Rows are locked in one order.
        ordered.sort_by(|a, b| a.0.connector_id.cmp(&b.0.connector_id));
        let done = ctx.transaction_boxed(Cause::operation("connector.Register"), |tx| {
            let ordered = &ordered;
            Box::pin(async move {
                for (registration, r#use) in ordered {
                    self.take_over(tx, registration, *r#use).await?;
                }
                Ok::<_, Fault>(())
            })
        });
        done.await.map_err(|fault| match fault {
            Fault::Database(_) => ConnectorError::IllegalState.into(),
            other => refusal(other),
        })
    }

    async fn take_over(
        &self,
        tx: &mut Tx<'_>,
        r: &Registration,
        r#use: ConnectorUse,
    ) -> Result<(), Fault> {
        let operations: Vec<Value> = r.operations.iter().map(OperationSpec::json).collect();
        let operations = Value::from(operations).to_string();
        let rules = r.rules.json().to_string();
        // Kept from the first registration on; this value is then not used.
        let path = self.random_path();
        let now = self.now();
        let id = r.connector_id.as_str();
        tx.run::<PutRegistration>((
            id,
            &r.types,
            &r.document_id,
            &r.digest[..],
            &r.program,
            &r.gate,
            &r.version,
            &r.build_id[..],
            &rules,
            &path,
        ))
        .await?;
        tx.run::<DropOperations>((id,)).await?;
        tx.run::<PutOperations>((id, &operations)).await?;
        tx.run::<AddHealth>((id, now)).await?;
        if r#use == ConnectorUse::Retired {
            self.done_with(tx, id).await?;
        }
        tx.run::<SetUse>((id, r#use.code(), now)).await?;
        Ok(())
    }

    /// Refuses to retire while work is open or the connector drains too shortly.
    async fn done_with(&self, tx: &mut Tx<'_>, id: &str) -> Result<(), Fault> {
        let minimum = self.ports().settings().drain_minimum;
        let since = self.now().earlier(minimum);
        let found = tx.optional::<OpenWork>((id, since)).await?;
        let Some((Some(calls), Some(callbacks), Some(files), early)) = found else {
            return Err(Fault::Damaged);
        };
        let count = |n: i32| u32::try_from(n).map_err(|_| Fault::Damaged);
        if calls != 0 || callbacks != 0 || files != 0 || early == Some(true) {
            let work = ConnectorError::OpenWork {
                calls: count(calls)?,
                callbacks: count(callbacks)?,
                files: count(files)?,
            };
            return Err(work.into());
        }
        Ok(())
    }
}
