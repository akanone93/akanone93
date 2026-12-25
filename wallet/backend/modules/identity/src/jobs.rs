// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The end of the keys of a removed phone at the PIN service and the guard (`IDN-042`). The job
//! is stored with the removal and repeated until both have confirmed it.

use kit_contract::{Admitted, Call, Principal, Token};
use kit_db::{At, Cause, Context, Database, DbError, Reason, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{DeviceId, Instant, PartyId};
use kit_jobs::{Job, Plan, Ran, Runner, Running, Task, Trouble};
use pin::{EndPhoneRequest, PinApi};

use crate::complete::uuid;
use crate::module::{Fault, Outside, SignIn, row};
use crate::queries::PhoneKeys;
use crate::recovery_jobs::{Due, Finish, Half};

const END_PHONE: Plan = Plan::new("identity.EndPhone").with_attempts(u32::MAX);
const UNCONFIRMED: Reason = Reason::new("unconfirmed");

/// Stores the job in the transaction of the removal. It is due at once.
pub(crate) async fn end_phone_later(
    tx: &mut Tx<'_>,
    party: PartyId,
    device: DeviceId,
) -> Result<(), Fault> {
    let past = Instant::from_unix_millis(0).map_err(|_| Fault::damaged())?;
    let content = party.to_bytes();
    let store = crate::Storage;
    kit_jobs::add(tx, store, &END_PHONE, device, &content, At(past)).await?;
    Ok(())
}

struct EndPhone<'a, P, O>(&'a SignIn<P, O>);

impl<P, O> EndPhone<'_, P, O>
where
    P: PinApi<Store = kit_contract::NoStore> + Send + Sync,
    O: Outside,
{
    async fn end(&self, ctx: &mut Context, task: &Task) -> Result<(), Fault> {
        let device = DeviceId::parse(task.key()).map_err(|_| Fault::damaged())?;
        let party = <[u8; 16]>::try_from(task.content())
            .ok()
            .and_then(|bytes| PartyId::from_bytes(bytes).ok())
            .ok_or_else(Fault::damaged)?;
        let id = row(device.to_bytes());
        let keys = ctx
            .read_boxed(|rx| {
                Box::pin(async move { rx.all::<PhoneKeys>((id,)).await.map_err(Fault::from) })
            })
            .await?;
        let mut confirmed = true;
        for (kind, thumbprint) in &keys {
            confirmed &= if kind == "phone" {
                self.at_pin(party, thumbprint).await
            } else {
                self.0.outside.end_key(party, device, thumbprint).await == Some(true)
            };
        }
        if !confirmed {
            return Err(Fault::General(kit_errors::GeneralError::ChangedMeanwhile));
        }
        self.0.boundaries.step_boundary(Boundary::new(
            "identity.jobs",
            "end 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::job(END_PHONE.name()), |tx| {
            Box::pin(async move { Ok::<_, Fault>(task.finish(tx, crate::Storage).await?) })
        })
        .await
    }

    async fn at_pin(&self, party_id: PartyId, thumbprint: &str) -> bool {
        let operation = "identity.RemoveDevice";
        let cell = self.0.trust.cell;
        let sender = Principal::module(cell, kit_contract::Module::Identity, operation);
        let hash = self.0.secrets.hash("end_phone", &[thumbprint.as_bytes()]);
        let parsed = Token::parse(thumbprint);
        let (Some(sender), Some(key), Ok(phone_key)) = (sender, uuid(&hash), parsed) else {
            return false;
        };
        let now = At(self.0.clock.now());
        let deadline = now.later(core::time::Duration::from_secs(30)).0;
        let outgoing = Call::new(sender, deadline).with_key(key);
        let Ok(admitted) = Admitted::<pin::op::EndPhone>::check(&outgoing) else {
            return false;
        };
        let request = EndPhoneRequest {
            party_id,
            phone_key,
        };
        self.0
            .pin
            .end_phone(&mut (), &admitted, request)
            .await
            .is_ok()
    }
}

impl<P, O> Job for EndPhone<'_, P, O>
where
    P: PinApi<Store = kit_contract::NoStore> + Send + Sync,
    O: Outside,
{
    fn plan(&self) -> &Plan {
        &END_PHONE
    }

    fn run<'a>(&'a self, ctx: &'a mut Context, task: &'a Task) -> Running<'a> {
        Box::pin(async move {
            let ended = self.end(ctx, task).await;
            ended.map_err(|_| Trouble::Again(UNCONFIRMED))
        })
    }
}

impl<P, O> SignIn<P, O>
where
    P: PinApi<Store = kit_contract::NoStore> + Send + Sync,
    O: Outside,
{
    /// Does one job of the module that is due; `None` means that nothing is due. The program
    /// calls it for as long as it runs.
    ///
    /// # Errors
    /// Every `DbError` around the job.
    pub async fn run_job(&self, database: &Database) -> Result<Option<Ran>, DbError> {
        let job = EndPhone(self);
        let due = Due(self);
        let finish = Finish(self);
        let jobs: [&dyn Job; 4] = [&job, &Half(self.boundaries.clone()), &due, &finish];
        Runner::new(crate::Storage, database, &*self.clock, &jobs)
            .run_next()
            .await
    }
}
