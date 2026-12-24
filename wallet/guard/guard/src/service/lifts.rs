// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `guard.PutStop` for an order that lifts: it acts only with two staff signatures that the guard
//! checks itself (`GRD-018`). The lift that a person asks for with own proofs is not served: no
//! content is defined that such proofs would confirm.

use proofs::{Effect, Instant, LiftProof, StaffKind, Stop, StopAction, Word as _};
use tokio_postgres::types::ToSql;

use super::{Clock, Guard, Operation, Signer, within};
use crate::canonical::Sheet;
use crate::home::Desk;
use crate::refusal::GuardError;
use crate::request::StaffSignature;
use crate::staff::{StaffList, When};
use crate::store::journal::{self, Pack};
use crate::store::{self, Fault, maybe, millis, run};

const REFUSED: GuardError = GuardError::EvidenceInvalid;
const PERMISSION: &str = "wallet.watch.lift";

/// The complete content of a lift whose hash the staff sign: number, scope and level of the
/// order.
///
/// # Errors
/// The refusal of the canonical form.
pub fn lift_content(
    n: u64,
    scope: &proofs::Scope,
    level: Option<proofs::ServiceLevel>,
) -> Result<String, proofs::Refusal> {
    Sheet::default()
        .text("n", n.to_string())
        .text("scope", scope.write())
        .maybe("level", level.map(|level| level.write()))
        .write()
}

impl<S: Signer, C: Clock> Guard<S, C> {
    /// Takes a lift of the watch with the two signatures of staff. It ends the orders of its
    /// scope with a lower number.
    ///
    /// # Errors
    /// `EVIDENCE_INVALID`; `GUARD_UNAVAILABLE`.
    pub async fn lift_stop(
        &self,
        caller: &str,
        statement: &str,
        signatures: &[StaffSignature],
    ) -> Result<(), GuardError> {
        within(async move {
            self.may(Operation::PutStop, caller)?;
            let body_n = self.lift_order(statement, self.clock.now())?.n;
            let mut client = self.pool.get().await.map_err(Fault::from)?;
            let (transaction, now) = self.adding(caller, &mut client).await?;
            let n = store::signed(body_n)?;
            let query = "SELECT statement = $2 FROM guard.stop WHERE n = $1";
            let values: [&(dyn ToSql + Sync); 2] = [&n, &statement];
            if let Some(row) = maybe(&*transaction, query, &values).await? {
                let same: bool = row.try_get(0).map_err(Fault::from)?;
                return if same { Ok(()) } else { Err(REFUSED) };
            }
            let list = store::staff::load(&*transaction).await?;
            let order = self.lifted(&list, statement, signatures, now)?;
            let [first, second] = &order.staff;
            let query = "SELECT guard.lift_stop($1, $2, $3, $4, $5, $6)";
            let level = order.level.map(|level| level.write());
            let scope = order.scope.write();
            let values: [&(dyn ToSql + Sync); 6] = [&n, &statement, &scope, &level, first, second];
            run(&*transaction, query, &values).await?;
            let query = "SELECT guard.heard($1, $2)";
            let times = (millis(order.issued)?, millis(now)?);
            run(&*transaction, query, &[&times.0, &times.1]).await?;
            let proof = Pack::default()
                .at(now)
                .text(statement)
                .signatures(signatures);
            journal::note(&*transaction, "lift", &body_n.to_string(), &proof).await?;
            self.seal(&*transaction, true).await?;
            transaction.commit().await.map_err(Fault::from)?;
            Ok(())
        })
        .await
    }

    /// The order of the watch that lifts with two staff.
    fn lift_order(&self, statement: &str, now: Instant) -> Result<Lifted, GuardError> {
        let mut desk = Desk::new(&self.home, now);
        let stop = desk
            .open::<Stop>(statement, &self.home.watch, false)
            .ok_or(REFUSED)?;
        let body = stop.body();
        let StopAction::Lift(order) = &body.action else {
            return Err(REFUSED);
        };
        if !matches!(order.needs, LiftProof::TwoStaff) {
            return Err(REFUSED);
        }
        Ok(Lifted {
            n: body.n,
            scope: order.scope.clone(),
            level: order.level,
            issued: stop.common().iat,
            id: stop.common().jti.as_str().to_owned(),
            staff: [String::new(), String::new()],
        })
    }

    /// The order with the two persons who have signed it, each checked.
    pub(super) fn lifted(
        &self,
        list: &StaffList,
        statement: &str,
        signatures: &[StaffSignature],
        now: Instant,
    ) -> Result<Lifted, GuardError> {
        let mut order = self.lift_order(statement, now)?;
        let when = When {
            now,
            day_begins: self.home.day_begins(),
            origins: &self.home.origins,
        };
        let two = list
            .check_two(signatures, (&[PERMISSION], PERMISSION), when)
            .ok_or(REFUSED)?;
        let complete = lift_content(order.n, &order.scope, order.level).map_err(|_| REFUSED)?;
        let fits = two.in_console
            && two.are_for(StaffKind::StopLift, &order.id, &complete)
            && two.content.op.as_str() == "watch.SignLift"
            && two.content.effect == Effect::Loosens;
        if !fits {
            return Err(REFUSED);
        }
        order.staff = two.staff;
        Ok(order)
    }
}

/// A lift as the watch ordered it.
pub(super) struct Lifted {
    pub(super) n: u64,
    pub(super) scope: proofs::Scope,
    pub(super) level: Option<proofs::ServiceLevel>,
    issued: Instant,
    id: String,
    staff: [String; 2],
}
