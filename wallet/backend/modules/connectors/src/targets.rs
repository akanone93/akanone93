// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Targets of file deliveries: registered by their owner with an approval that the gate checks,
//! and used only after a test delivery (`CNX-074`, `CNX-076`). Only the gate resolves and
//! reaches an address.

use kit_contract::{Halt, Module};
use kit_db::{Cause, Context, RowId};
use kit_flow::{Boundary, Moment};
use serde_json::json;

use crate::calls::caller;
use crate::classify::Passing;
use crate::fault::{Fault, halt};
use crate::module::{CHECK_TIME, ConnectorModule};
use crate::outside::{Alarm, GateAnswer, NewTarget, Program};
use crate::queries::{FindTarget, PutTarget, SetTarget, TargetJson};
use crate::registry::read_json;
use crate::{ConnectorError, ConnectorTarget, ConnectorTargetWay, PutTargetRequest};

impl ConnectorModule {
    pub(crate) async fn put_one(
        &self,
        ctx: &mut Context,
        module: Option<Module>,
        request: PutTargetRequest,
    ) -> Result<ConnectorTarget, Halt<ConnectorError>> {
        let owner = caller(module).map_err(halt)?.name();
        let connector = request.connector_id.as_str();
        self.registered(ctx, connector).await.map_err(halt)?;
        let reference = request.target_ref.as_str();
        // A target of another owner, and a removed one, stays as it is.
        if let Some((of, by, state, _)) = self.target(ctx, reference).await.map_err(halt)?
            && (of != connector || by != owner || state == "removed")
        {
            return Err(ConnectorError::IllegalState.into());
        }
        let target = NewTarget {
            target_ref: reference.to_owned(),
            way: ConnectorTargetWay::code(request.way).to_owned(),
            host: request.host.reveal_for(&Passing).clone(),
            port: request.port,
            path: request
                .path
                .as_ref()
                .map(|p| p.reveal_for(&Passing).clone()),
            sign_in_name: request
                .sign_in_name
                .as_ref()
                .map(|p| p.reveal_for(&Passing).clone()),
            host_key_sha256: request
                .host_key_sha256
                .as_ref()
                .map(|p| p.as_str().to_owned()),
            evidence: request.evidence.as_str().to_owned(),
        };
        let program = self.program(connector).map_err(halt)?;
        let asked = program.put_target(connector.to_owned(), target.clone());
        let public_key = self.gate_says(connector, asked).await?;
        let row = json!({"target_ref": target.target_ref, "connector_id": connector,
            "owner": owner, "subject": request.subject.as_ref().map(kit_contract::EntityRef::as_str),
            "way": target.way, "host": target.host, "port": target.port, "path": target.path,
            "sign_in_name": target.sign_in_name, "host_key_sha256": target.host_key_sha256,
            "public_key": public_key, "evidence": target.evidence})
        .to_string();
        let boundary = Boundary::new("connector.PutOne", "store", Moment::BeforeChange);
        self.0.boundaries.step_boundary(boundary);
        let done = ctx.transaction_boxed(Cause::operation("connector.PutTarget"), |tx| {
            let row = &row;
            Box::pin(async move {
                if tx.run::<PutTarget>((row,)).await? == 0 {
                    return Err(ConnectorError::IllegalState.into());
                }
                let text = tx
                    .optional::<TargetJson>((reference,))
                    .await?
                    .and_then(|r| r.0);
                read_json(&text.ok_or(Fault::Damaged)?)
            })
        });
        done.await.map_err(halt)
    }

    /// Delivers the test file, or destroys the key pair, and moves the state with it.
    pub(crate) async fn change_target(
        &self,
        ctx: &mut Context,
        module: Option<Module>,
        reference: &str,
        remove: bool,
    ) -> Result<ConnectorTarget, Halt<ConnectorError>> {
        let (connector, read) = self
            .own_target(ctx, module, reference)
            .await
            .map_err(halt)?;
        let program = self.program(&connector).map_err(halt)?;
        let asked = if remove {
            program.remove_target(connector.clone(), reference.to_owned())
        } else {
            program.test_target(connector.clone(), reference.to_owned())
        };
        self.gate_says(&connector, asked).await?;
        let state = if remove { "removed" } else { "active" };
        let now = self.now();
        let boundary = Boundary::new("connector.ChangeTarget", "store", Moment::BeforeChange);
        self.0.boundaries.step_boundary(boundary);
        let done = ctx.transaction_boxed(Cause::operation("connector.TestTarget"), |tx| {
            Box::pin(async move {
                if tx.run::<SetTarget>((reference, state, now, read)).await? == 0 {
                    return Err(ConnectorError::TargetNotActive.into());
                }
                let text = tx
                    .optional::<TargetJson>((reference,))
                    .await?
                    .and_then(|r| r.0);
                read_json(&text.ok_or(Fault::Damaged)?)
            })
        });
        done.await.map_err(halt)
    }

    pub(crate) async fn one_target(
        &self,
        ctx: &mut Context,
        module: Option<Module>,
        reference: &str,
    ) -> Result<ConnectorTarget, Fault> {
        self.own_target(ctx, module, reference).await?;
        let found = ctx.read_boxed(|rx| {
            Box::pin(async move { Ok::<_, Fault>(rx.optional::<TargetJson>((reference,)).await?) })
        });
        let text = found.await?.and_then(|r| r.0);
        read_json(&text.ok_or(Fault::Damaged)?)
    }

    /// The connector of a target that the calling module owns and has not removed.
    async fn own_target(
        &self,
        ctx: &mut Context,
        module: Option<Module>,
        reference: &str,
    ) -> Result<(String, RowId), Fault> {
        let owner = caller(module)?.name();
        match self.target(ctx, reference).await? {
            Some((connector, by, state, read)) if by == owner && state != "removed" => {
                Ok((connector, read))
            }
            _ => Err(ConnectorError::TargetNotActive.into()),
        }
    }

    async fn target(
        &self,
        ctx: &mut Context,
        reference: &str,
    ) -> Result<Option<(String, String, String, RowId)>, Fault> {
        let found = ctx.read_boxed(|rx| {
            Box::pin(async move { Ok::<_, Fault>(rx.optional::<FindTarget>((reference,)).await?) })
        });
        found.await
    }

    fn program(&self, connector: &str) -> Result<std::sync::Arc<dyn Program>, Fault> {
        let program = self.ports().program(connector);
        program.ok_or_else(|| ConnectorError::ConnectorClosed { next_opening: None }.into())
    }

    async fn gate_says<T: Send>(
        &self,
        connector: &str,
        asked: crate::outside::Later<'_, Option<GateAnswer<T>>>,
    ) -> Result<T, Halt<ConnectorError>> {
        match tokio::time::timeout(CHECK_TIME, asked).await.ok().flatten() {
            None => Err(Self::unknown(self.new_row(), None)),
            Some(GateAnswer::Done(value)) => Ok(value),
            Some(GateAnswer::Unsigned) => {
                self.ports().alarm(connector, Alarm::CredentialUnsigned);
                Err(ConnectorError::SignatureMissing.into())
            }
            Some(GateAnswer::Refused) => {
                self.ports().alarm(connector, Alarm::Address);
                Err(ConnectorError::AddressNotAllowed.into())
            }
        }
    }
}
