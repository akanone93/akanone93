// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The lift that acts: `risk` and the watch get the evidence, and the stop ends with both.

use kit_contract::Strength;
use kit_db::{Cause, Context, RowId, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{ApprovalId, DeviceId, SessionId, StaffId, StopOrderId};
use tokio::time::timeout;

use crate::fault::Fault;
use crate::module::{TrustModule, party_of, row};
use crate::ports::{Enforcer, LiftProof, Ports};
use crate::queries::{
    EndLift, Keep, LiftRow, NoteLift, PostponeLift, Resend, SendLift, Settle, StopRow,
};
use crate::steps::Which;
use crate::stop::hold;
use crate::tell::tell;
use crate::view::{coded, stop};
use crate::{TrustEmergencyStopLifted, TrustError, TrustEvent, TrustLiftWay, TrustStopState};

const ACT: &str = "trust.RunLift";
/// The columns of `queries/lift_row.sql`, with the number of the lift and of the stop.
struct Running {
    way: TrustLiftWay,
    proof: LiftProof,
    lift_no: i64,
    risk: bool,
    watch: bool,
}

async fn running(tx: &mut Tx<'_>, party: RowId) -> Result<Option<Running>, Fault> {
    let Some(found) = stop(tx.optional::<StopRow>((party,)).await?)? else {
        return Ok(None);
    };
    let Some(lift) = tx.optional::<LiftRow>((party, "lifting")).await? else {
        return Ok(None);
    };
    let (
        Some(way),
        person,
        device,
        approval,
        strength,
        content,
        session,
        face,
        first,
        second,
        risk,
        watch,
        true,
    ) = lift
    else {
        return Ok(None);
    };
    let way = coded(TrustLiftWay::ALL, TrustLiftWay::code, &way)?;
    let bad = |_| Fault::Damaged("lift");
    let staff = match (first, second) {
        (Some(first), Some(second)) => Some((
            StaffId::from_bytes(*first.as_bytes()).map_err(bad)?,
            StaffId::from_bytes(*second.as_bytes()).map_err(bad)?,
        )),
        _ => None,
    };
    let order = found
        .order_id
        .map(|id| StopOrderId::from_bytes(*id.as_bytes()));
    let proof = LiftProof {
        party: party_of(party)?,
        stop_no: u64::try_from(found.no).map_err(|_| Fault::Damaged("stop"))?,
        way,
        stop_order: order.transpose().map_err(bad)?,
        person: person.map(party_of).transpose()?,
        device: device
            .map(|d| DeviceId::from_bytes(*d.as_bytes()))
            .transpose()
            .map_err(bad)?,
        session: session
            .map(|s| SessionId::from_bytes(*s.as_bytes()))
            .transpose()
            .map_err(bad)?,
        approval: approval
            .map(|a| ApprovalId::from_bytes(*a.as_bytes()))
            .transpose()
            .map_err(bad)?,
        strength: strength.map(|word| match word.as_str() {
            "approve_plus" => Strength::ApprovePlus,
            _ => Strength::Approve,
        }),
        content,
        face_check: face,
        staff,
    };
    Ok(Some(Running {
        way,
        proof,
        lift_no: found.lift_no,
        risk,
        watch,
    }))
}

/// The answers of `risk` and the watch, written down. Returns whether the stop has to be sent
/// again, because it was kept while their calls could still arrive or one refused.
async fn answered(
    tx: &mut Tx<'_>,
    lift: &Running,
    (risk, watch): (Option<bool>, Option<bool>),
) -> Result<bool, Fault> {
    let party = row(lift.proof.party.to_bytes());
    hold(tx, party).await?;
    let found = stop(tx.optional::<StopRow>((party,)).await?)?;
    let same =
        found.is_some_and(|s| s.state == TrustStopState::Lifting && s.lift_no == lift.lift_no);
    let refused = risk == Some(false) || watch == Some(false);
    if same && !refused {
        let yes = (risk == Some(true), watch == Some(true));
        tx.run::<NoteLift>((party, lift.lift_no, yes.0, yes.1))
            .await?;
        if tx.run::<EndLift>((party, lift.lift_no)).await? == 1 {
            let event = TrustEvent::EmergencyStopLifted(TrustEmergencyStopLifted {
                party_id: lift.proof.party,
                way: lift.way,
            });
            tell(tx, lift.proof.party, event).await?;
        }
        return Ok(false);
    }
    if same {
        tx.run::<Keep>((party,)).await?;
    }
    if risk.is_some() && watch.is_some() && tx.run::<Settle>((party,)).await? == 1 {
        tx.run::<Resend>((party,)).await?;
    }
    Ok(true)
}

impl<P: Ports> TrustModule<P> {
    /// The lift of a party, if its time has come: `risk` and the watch each get the evidence.
    /// The stop ends only when both have answered yes.
    pub(crate) async fn run_lift(&self, ctx: &mut Context, party: RowId) -> Result<(), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "trust.lift",
            "run_lift 1",
            Moment::BeforeChange,
        ));
        let found = ctx
            .transaction_boxed(Cause::operation(ACT), |tx| {
                Box::pin(async move { running(tx, party).await })
            })
            .await?;
        let Some(lift) = found else {
            return Ok(());
        };
        let stands = match (lift.proof.person, lift.way) {
            (Some(person), way) if way != TrustLiftWay::Branch => {
                let stopped = self.protection(ctx, lift.proof.party).await?;
                let stopped = stopped.and_then(|stop| stop.stopped_at);
                self.phone_stands(person, lift.proof.device, stopped).await
            }
            _ => Ok(()),
        };
        match stands {
            Err(Fault::Own(TrustError::DeviceTooNew)) => {
                return self.keep(ctx, lift.proof.party).await;
            }
            Err(Fault::General(_)) => return self.postpone(ctx, party, lift.lift_no).await,
            other => other?,
        }
        if self.level_permits_lift().await.is_err() {
            return self.postpone(ctx, party, lift.lift_no).await;
        }
        let window = self.timing.step.saturating_mul(2).as_millis();
        let window = i64::try_from(window).map_err(|_| Fault::Damaged("window"))?;
        let no = lift.lift_no;
        self.boundaries.step_boundary(Boundary::new(
            "trust.lift",
            "run_lift 2",
            Moment::BeforeChange,
        ));
        let sent = ctx
            .transaction_boxed(Cause::operation(ACT), |tx| {
                Box::pin(async move {
                    hold(tx, party).await?;
                    let sent = tx.run::<SendLift>((party, no, window)).await?;
                    Ok::<_, Fault>(sent)
                })
            })
            .await?;
        if sent != 1 {
            return Ok(());
        }
        let ask = |enforcer, done: bool| {
            let proof = &lift.proof;
            async move {
                if done {
                    return Some(true);
                }
                self.boundaries.step_boundary(Boundary::new(
                    "trust.lift",
                    "run_lift 3",
                    Moment::BeforeSending,
                ));
                let call = self.ports.lift(enforcer, proof);
                timeout(self.timing.step, call).await.ok().flatten()
            }
        };
        let answers = tokio::join!(
            ask(Enforcer::Risk, lift.risk),
            ask(Enforcer::Watch, lift.watch)
        );
        self.boundaries.step_boundary(Boundary::new(
            "trust.lift",
            "run_lift 4",
            Moment::BeforeStoring,
        ));
        let again = ctx
            .transaction_boxed(Cause::operation(ACT), |tx| {
                let lift = &lift;
                Box::pin(async move { answered(tx, lift, answers).await })
            })
            .await?;
        if again {
            self.run_steps(ctx, Which::Party(party), self.timing.step)
                .await?;
        }
        Ok(())
    }

    async fn postpone(&self, ctx: &mut Context, party: RowId, no: i64) -> Result<(), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "trust.lift",
            "postpone 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation(ACT), |tx| {
            Box::pin(async move {
                hold(tx, party).await?;
                tx.run::<PostponeLift>((party, no)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }
}
