// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What time does without a request: idle persons are suspended, rights end unused or unconfirmed (STF-023, STF-024),
//! changes expire (STF-036) and emergency accesses end. Each only takes away.

use kit_flow::{Boundary, Moment};
use std::sync::Arc;

use kit_contract::{Code, Refusal};
use kit_db::{Cause, Context, Tx};
use kit_ids::StaffChangeId;

use crate::changes::{person_changed, tell};
use crate::common::{staff_id, uuid_text};
use crate::fault::{Fault, refusal};
use crate::module::{Core, id};
use crate::queries::{
    AskReviews, EndEmergencies, EndUnused, ExpireChanges, LapseReviews, NoticeUnused, SuspendIdle,
};
use crate::{
    Outside, StaffChangeClass, StaffChangeExpired, StaffChangeKind, StaffEmergencyEnded,
    StaffError, StaffEvent, StaffModule, StaffPersonState, StaffReviewDue, StaffRightEndsSoon,
};

async fn expire(tx: &mut Tx<'_>) -> Result<(), Fault> {
    for (change, kind, class, content_digest, by) in tx.all::<ExpireChanges>(()).await? {
        let change = id(change, StaffChangeId::from_bytes)?;
        let event = StaffEvent::ChangeExpired(StaffChangeExpired {
            change_id: change,
            kind: StaffChangeKind::of(&kind).ok_or(Fault::Damaged)?,
            change_class: StaffChangeClass::of(&format!("s{class}")).ok_or(Fault::Damaged)?,
            digest: kit_contract::Hash::parse(&crate::common::hex(&content_digest))
                .map_err(|_| Fault::Damaged)?,
            person_ids: vec![staff_id(by)?],
        });
        tell(tx, change, event).await?;
    }
    Ok(())
}

async fn end_emergencies(tx: &mut Tx<'_>) -> Result<(), Fault> {
    for (entry, person, procedure) in tx.all::<EndEmergencies>(()).await? {
        let person = staff_id(person)?;
        let event = StaffEvent::EmergencyEnded(StaffEmergencyEnded {
            emergency_id: uuid_text(entry)?,
            person_id: person,
            procedure: Code::parse(&procedure).map_err(|_| Fault::Damaged)?,
        });
        tell(tx, person, event).await?;
    }
    Ok(())
}

/// Suspends every person without a sign-in for 45 days, also one who never tries again (§3).
async fn suspend_idle(tx: &mut Tx<'_>) -> Result<(), Fault> {
    for (person,) in tx.all::<SuspendIdle>(()).await? {
        let step = (Some(StaffPersonState::Active), StaffPersonState::Suspended);
        person_changed(tx, staff_id(person)?, step, "dormant").await?;
    }
    Ok(())
}

impl<O: Outside + 'static> Core<O> {
    async fn rights_by_time(&self, tx: &mut Tx<'_>) -> Result<(), Fault> {
        let days = self.rules(tx).await?.set.unused_life;
        let days = i32::try_from(days).map_err(|_| Fault::Damaged)?;
        // The holder is told 14 days before an unused right ends (STF-023).
        for (person, right, ends_at) in tx.all::<NoticeUnused>((days,)).await? {
            let person = staff_id(person)?;
            let event = StaffEvent::RightEndsSoon(StaffRightEndsSoon {
                person_id: person,
                right: Code::parse(&right).map_err(|_| Fault::Damaged)?,
                ends_at: ends_at.0,
            });
            tell(tx, person, event).await?;
        }
        tx.optional::<EndUnused>((days,)).await?;
        tx.optional::<LapseReviews>(()).await?;
        for (unit, asked) in tx.all::<AskReviews>(()).await? {
            let event_unit = unit.as_str();
            let event = StaffEvent::ReviewDue(StaffReviewDue {
                unit: Code::parse(event_unit).map_err(|_| Fault::Damaged)?,
                count: u32::try_from(asked).map_err(|_| Fault::Damaged)?,
            });
            let subject = crate::common::named_subject("unit", event_unit);
            tell(tx, subject, event).await?;
        }
        Ok(())
    }
}

impl<O: Outside + 'static> StaffModule<O> {
    /// Ends what has run out. To be called at least every minute.
    ///
    /// # Errors
    /// `WLT-0010` if the database gives no clear answer.
    pub async fn follow_time(&self, ctx: &mut Context) -> Result<(), Refusal<StaffError>> {
        let done = async {
            let core = Arc::clone(&self.0);
            self.0.boundaries.step_boundary(Boundary::new(
                "staff.upkeep",
                "follow_time 1",
                Moment::BeforeChange,
            ));
            ctx.transaction_boxed(Cause::operation("staff.FollowTime"), move |tx| {
                let core = Arc::clone(&core);
                Box::pin(async move {
                    // Persons before their assignments: one order of locks.
                    suspend_idle(tx).await?;
                    core.rights_by_time(tx).await?;
                    expire(tx).await?;
                    end_emergencies(tx).await
                })
            })
            .await?;
            Ok::<_, Fault>(())
        };
        done.await.map_err(refusal)
    }
}
