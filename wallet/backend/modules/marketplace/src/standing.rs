// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What changes the standing of a partner: suspension, restoring, and what follows from it
//! (`MKT-003` to `MKT-006`).

use crate::ports::code;
use crate::queries::{
    Destination, EndPartner, OverduePartners, PartnerOfParty, RestorePartner, SuspendPartner,
};
use crate::{
    Alert, Fault, MarketError, MarketEvent, MarketMiniAppRemoved, MarketModule, MarketPartnerState,
    MarketPartnerStatusChanged, Standing,
};
use kit_db::{Cause, Context, DbError, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{PartnerId, PartyId, ShopId};

/// Publishes `market.partnerStatusChanged`, at which `consent` ends its records (`MKT-006`).
pub(crate) async fn status_changed(
    tx: &mut Tx<'_>,
    id: &str,
    state: MarketPartnerState,
    reason: &str,
) -> Result<(), Fault> {
    let event = MarketEvent::PartnerStatusChanged(MarketPartnerStatusChanged {
        partner_id: PartnerId::parse(id).map_err(|_| Fault::Damaged("partner"))?,
        state,
        reason_code: code(reason).ok_or(Fault::invalid("reason_code"))?,
    });
    kit_events::write(tx, id, &event).await?;
    Ok(())
}

/// Publishes `market.miniAppRemoved` for a mini app or one of its versions.
pub(crate) async fn removed(
    tx: &mut Tx<'_>,
    mini_app: &str,
    version: Option<i32>,
    reason: &str,
) -> Result<(), DbError> {
    let (Ok(id), Some(reason_code)) = (kit_ids::MiniAppId::parse(mini_app), code(reason)) else {
        return Err(DbError::Spoiled);
    };
    let event = MarketEvent::MiniAppRemoved(MarketMiniAppRemoved {
        mini_app_id: id,
        version: version.and_then(|v| u32::try_from(v).ok()),
        reason_code,
    });
    kit_events::write(tx, mini_app, &event).await?;
    Ok(())
}

impl MarketModule {
    /// Suspends at once; also an already suspended partner gets the stopper added.
    pub(crate) async fn suspend(
        &self,
        tx: &mut Tx<'_>,
        id: &str,
        by: (&str, Option<&str>),
        reason: &str,
        stoppers: &[&str],
    ) -> Result<(), Fault> {
        let values = (id, by.0, by.1, reason, stoppers);
        tx.run::<SuspendPartner>(values).await?;
        status_changed(tx, id, MarketPartnerState::Suspended, reason).await?;
        let alert = Alert {
            reason: "partner_suspended",
            subject: id.to_owned(),
        };
        self.company.alert(tx, alert).await?;
        Ok(())
    }

    /// Two staff members who did not stop restore a suspended partner (`MKT-020`).
    pub(crate) async fn restore(
        &self,
        tx: &mut Tx<'_>,
        id: &str,
        stoppers: &[String],
        overdue: bool,
        by: (&str, &str),
        reason: &str,
    ) -> Result<(), Fault> {
        if stoppers.iter().any(|one| one == by.0 || one == by.1) {
            return Err(Fault::not_allowed());
        }
        let days = i64::from(self.settings.review_days);
        let values = (id, by.0, by.1, reason, overdue, days);
        tx.run::<RestorePartner>(values).await?;
        status_changed(tx, id, MarketPartnerState::Active, reason).await
    }

    /// Takes `party.statusChanged`: a restricted or closed organisation loses its application
    /// or is suspended (`MKT-003`). It never restores, and a repeat changes nothing.
    ///
    /// # Errors
    /// Those of the database.
    pub async fn organisation_changed(
        &self,
        ctx: &mut Context,
        organisation: PartyId,
        standing: Standing,
    ) -> Result<(), Fault> {
        if !matches!(standing, Standing::Restricted | Standing::Closed) {
            return Ok(());
        }
        let party = organisation.to_string();
        self.boundaries.step_boundary(Boundary::new(
            "market.organisationChanged",
            "suspend",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::event("market.organisationChanged"), |tx| {
            let party = &party;
            Box::pin(async move {
                let Some((id, state)) = tx.optional::<PartnerOfParty>((party,)).await? else {
                    return Ok(());
                };
                let reason = "organisation_restricted";
                match state.as_str() {
                    "active" => {
                        self.suspend(tx, &id, ("system", None), reason, &["system"])
                            .await?;
                    }
                    "applied" | "checking" | "approved" => {
                        tx.run::<EndPartner>((&id, "system", None, reason)).await?;
                        status_changed(tx, &id, MarketPartnerState::Ended, reason).await?;
                    }
                    _ => {}
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// Suspends the partners whose review is overdue by more than the grace time (`MKT-005`),
    /// at most 100 in one run, and says how many.
    ///
    /// # Errors
    /// Those of the database.
    pub async fn suspend_overdue(&self, ctx: &mut Context) -> Result<usize, Fault> {
        let grace = i64::from(self.settings.grace_days);
        self.boundaries.step_boundary(Boundary::new(
            "market.reviewDue",
            "suspend",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::job("market.reviewDue"), |tx| {
            Box::pin(async move {
                let due = tx.all::<OverduePartners>((grace, 100)).await?;
                for (id,) in &due {
                    let state = MarketPartnerState::Suspended;
                    status_changed(tx, id, state, "review_overdue").await?;
                    let alert = Alert {
                        reason: "review_overdue",
                        subject: id.clone(),
                    };
                    self.company.alert(tx, alert).await?;
                }
                Ok::<_, Fault>(due.len())
            })
        })
        .await
    }

    /// The shop to which the payments of a partner go (`MKT-004`); a partner that is not
    /// active or has no merchant account takes none (`MKT-006`).
    ///
    /// # Errors
    /// `WLT-2203`, and those of the database.
    pub async fn payment_destination(
        &self,
        tx: &mut Tx<'_>,
        partner: PartnerId,
    ) -> Result<ShopId, Fault> {
        let row = tx.optional::<Destination>((&partner.to_string(),)).await?;
        match row {
            Some((state, Some(shop))) if state == "active" => {
                ShopId::parse(&shop).map_err(|_| Fault::Damaged("shop"))
            }
            _ => Err(MarketError::ServiceStopped.into()),
        }
    }
}
