// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Partners: application, decision, record and life cycle (`MKT-001` to `MKT-006`).

use kit_contract::shared::queue::{QueueItem, QueueKind, QueuePriority};
use kit_contract::{Admitted, Code, EntityRef};
use kit_db::{Cause, Context, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{PartnerId, PartyId, ShopId};
use kit_money::Ppm;

use crate::module::{one_row, read_answer, two_staff};
use crate::once::Once;
use crate::ports::Organisation;
use crate::queries::{
    ActivatePartner, AddReview, ApprovePartner, BeginEnd, CheckPartner, CloseReview, EndPartner,
    InsertPartner, ListPartners, LockPartner, PartnerApps, PartnerOwner, PartnerRecord,
    PutContacts, RetirePartner, RetirePartnerRolling, ReviewPartner, WaitingReviews,
};
use crate::standing::{removed, status_changed};
use crate::{
    ApplyAsPartnerRequest, ApplyAsPartnerResponse, DecidePartnerRequest, DecidePartnerResponse,
    Fault, GetPartnerRequest, GetPartnerResponse, Levels, ListPartnersRequest,
    ListPartnersResponse, MarketDecision, MarketError, MarketEvent, MarketModule,
    MarketPartnerApproved, MarketPartnerState, PutContactsRequest, PutContactsResponse, Standing,
    op,
};

/// Entries of one page.
const PAGE: usize = 100;

/// The application with all four documents, or nothing.
struct Documents<'a> {
    contract: &'a str,
    dpa: &'a str,
    contacts: &'a str,
    bank: &'a str,
}

fn documents(request: &ApplyAsPartnerRequest) -> Option<Documents<'_>> {
    Some(Documents {
        contract: request.contract_ref.as_ref()?.as_str(),
        dpa: request.dpa_ref.as_ref()?.as_str(),
        contacts: request.incident_contacts_ref.as_ref()?.as_str(),
        bank: request.bank_account_ref.as_ref()?.as_str(),
    })
}

/// Who decides, with what, and what `parties` and `merchants` have said.
struct Decision<'a> {
    request: &'a DecidePartnerRequest,
    staff: String,
    second: String,
    organisation: Option<Organisation>,
}

/// The row of a partner, locked.
struct Locked {
    state: String,
    stoppers: Vec<String>,
    overdue: bool,
}

/// Service levels in the order of the statement (`MKT-065`).
fn levels(agreed: &Levels) -> Result<[i64; 4], Fault> {
    let wrong = || Fault::invalid("service_levels");
    let share = |ppm: Ppm| {
        let value = i64::from(ppm.parts());
        (0..=1_000_000).contains(&value).then_some(value)
    };
    Ok([
        share(agreed.availability).ok_or_else(wrong)?,
        share(agreed.errors).ok_or_else(wrong)?,
        share(agreed.payment_success).ok_or_else(wrong)?,
        i64::try_from(agreed.complaints).map_err(|_| wrong())?,
    ])
}

async fn lock(tx: &mut Tx<'_>, id: &str) -> Result<Locked, Fault> {
    let row = tx.optional::<LockPartner>((id,)).await?;
    let (_, state, stoppers, overdue) = row.ok_or(MarketError::PartnerNotFound)?;
    Ok(Locked {
        state,
        stoppers,
        overdue,
    })
}

impl MarketModule {
    pub(crate) async fn apply(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ApplyAsPartner>,
        request: &ApplyAsPartnerRequest,
        id: PartnerId,
    ) -> Result<ApplyAsPartnerResponse, Fault> {
        let (organisation, person) = self.acting(admitted, "company.owner").await?;
        self.boundaries.step_boundary(Boundary::new(
            "market.ApplyAsPartner",
            "check_organisation",
            Moment::BeforeSending,
        ));
        let known = self.outside.organisation(organisation).await?;
        let once = Once::of(admitted, request)?;
        self.boundaries.step_boundary(Boundary::new(
            "market.ApplyAsPartner",
            "apply",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("market.ApplyAsPartner"), |tx| {
            let (once, active) = (&once, known.standing == Standing::Active);
            Box::pin(async move {
                if let Some(first) = once.first(tx).await? {
                    return Ok(first);
                }
                let all = documents(request).filter(|_| active);
                let all = all.ok_or(MarketError::ApplicationIncomplete)?;
                let id_text = id.to_string();
                let party = organisation.to_string();
                let by = person.to_string();
                let channel = None;
                let values = (
                    &*id_text,
                    &*party,
                    all.contract,
                    all.dpa,
                    all.contacts,
                    all.bank,
                    channel,
                    &*by,
                );
                if tx.run::<InsertPartner>(values).await? == 0 {
                    return Err(MarketError::PartnerExists.into());
                }
                self.to_review(tx, &id_text, organisation).await?;
                let answer = ApplyAsPartnerResponse {
                    partner_id: id,
                    state: MarketPartnerState::Checking,
                };
                once.keep(tx, &answer).await?;
                Ok::<_, Fault>(answer)
            })
        })
        .await
    }

    /// Leaves the application for the queue `partner_review` (`MKT-002`).
    async fn to_review(&self, tx: &mut Tx<'_>, id: &str, party: PartyId) -> Result<(), Fault> {
        tx.run::<AddReview>((id, &party.to_string())).await?;
        tx.run::<CheckPartner>((id,)).await?;
        Ok(())
    }

    /// Puts what waits into the queue of staff, at most 100 in one run, and says how many it
    /// took. What the queue does not take stays and is offered again.
    ///
    /// # Errors
    /// Those of the database.
    pub async fn queue_reviews(&self, ctx: &mut Context) -> Result<usize, Fault> {
        let waiting = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<WaitingReviews>((100,)).await?) })
            })
            .await?;
        let mut taken = 0_usize;
        for (id, party) in waiting {
            self.boundaries.step_boundary(Boundary::new(
                "market.queueReviews",
                "put",
                Moment::BeforeSending,
            ));
            if self.company.queue(&item(&id, &party)?).await.is_err() {
                continue;
            }
            self.boundaries.step_boundary(Boundary::new(
                "market.queueReviews",
                "close",
                Moment::BeforeChange,
            ));
            ctx.transaction_boxed(Cause::job("market.queueReviews"), |tx| {
                let id = &id;
                Box::pin(async move {
                    tx.run::<CloseReview>((id,)).await?;
                    Ok::<_, Fault>(())
                })
            })
            .await?;
            taken = taken.saturating_add(1);
        }
        Ok(taken)
    }

    pub(crate) async fn decide(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::DecidePartner>,
        request: &DecidePartnerRequest,
    ) -> Result<DecidePartnerResponse, Fault> {
        let (staff, second) = two_staff(admitted)?;
        let party = self
            .owner_party(ctx, &request.partner_id.to_string())
            .await?;
        let asks = matches!(
            request.decision,
            MarketDecision::Approve | MarketDecision::Restore
        );
        let mut organisation = None;
        if asks {
            self.boundaries.step_boundary(Boundary::new(
                "market.DecidePartner",
                "check_organisation",
                Moment::BeforeSending,
            ));
            organisation = Some(self.outside.organisation(party).await?);
        }
        let decision = Decision {
            request,
            staff,
            second,
            organisation,
        };
        let once = Once::of(admitted, request)?;
        self.boundaries.step_boundary(Boundary::new(
            "market.DecidePartner",
            "decide",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("market.DecidePartner"), |tx| {
            let (once, decision) = (&once, &decision);
            Box::pin(async move {
                if let Some(first) = once.first(tx).await? {
                    return Ok(first);
                }
                let answer = self.decide_in(tx, decision).await?;
                once.keep(tx, &answer).await?;
                Ok::<_, Fault>(answer)
            })
        })
        .await
    }

    async fn owner_party(&self, ctx: &mut Context, id: &str) -> Result<PartyId, Fault> {
        let row = ctx
            .read_boxed(|rx| Box::pin(async move { rx.optional::<PartnerOwner>((id,)).await }))
            .await?;
        let (party, _) = row.ok_or(MarketError::PartnerNotFound)?;
        PartyId::parse(&party).map_err(|_| Fault::Damaged("party"))
    }

    async fn decide_in(
        &self,
        tx: &mut Tx<'_>,
        decision: &Decision<'_>,
    ) -> Result<DecidePartnerResponse, Fault> {
        let id = decision.request.partner_id.to_string();
        let row = lock(tx, &id).await?;
        let wrong = || Fault::invalid("decision");
        let state = match (decision.request.decision, row.state.as_str()) {
            (MarketDecision::Approve, "checking" | "approved" | "active") => {
                self.approve(tx, &id, &row.state, decision).await?
            }
            (MarketDecision::Refuse, "applied" | "checking" | "approved")
            | (MarketDecision::End, "active" | "suspended") => {
                self.end(tx, &id, &row.state, decision).await?
            }
            (MarketDecision::Suspend, "active") => {
                let reason = decision.request.reason_code.as_str();
                let both = [&*decision.staff, &*decision.second];
                self.suspend(
                    tx,
                    &id,
                    (&decision.staff, Some(&decision.second)),
                    reason,
                    &both,
                )
                .await?;
                MarketPartnerState::Suspended
            }
            (MarketDecision::Restore, "suspended") => {
                let known = decision.organisation.map(|o| o.standing);
                if known != Some(Standing::Active) {
                    return Err(Fault::not_allowed());
                }
                let signers = (&*decision.staff, &*decision.second);
                let reason = decision.request.reason_code.as_str();
                self.restore(tx, &id, &row.stoppers, row.overdue, signers, reason)
                    .await?;
                MarketPartnerState::Active
            }
            _ => return Err(wrong()),
        };
        Ok(DecidePartnerResponse {
            partner_id: decision.request.partner_id,
            state,
        })
    }

    async fn approve(
        &self,
        tx: &mut Tx<'_>,
        id: &str,
        state: &str,
        decision: &Decision<'_>,
    ) -> Result<MarketPartnerState, Fault> {
        let known = decision.organisation.ok_or(Fault::unavailable())?;
        if known.standing != Standing::Active {
            return Err(Fault::not_allowed());
        }
        let (staff, second) = (&*decision.staff, &*decision.second);
        let request = decision.request;
        let reason = request.reason_code.as_str();
        let days = i64::from(self.settings.review_days);
        if state == "active" {
            // The yearly review (`MKT-005`).
            tx.run::<ReviewPartner>((id, staff, second, reason, days))
                .await?;
            return Ok(MarketPartnerState::Active);
        }
        if state == "checking" {
            let limits = request.limits.as_ref().ok_or(Fault::invalid("limits"))?;
            let fee = request
                .fee_code
                .as_ref()
                .ok_or(Fault::invalid("fee_code"))?;
            let currency = limits.per_payment.currency();
            let all = [&limits.per_payment, &limits.per_day, &limits.per_mandate];
            if all
                .iter()
                .any(|m| m.currency() != currency || m.minor_units() <= 0)
            {
                return Err(Fault::invalid("limits"));
            }
            let levels = request.service_levels.as_ref().map(levels).transpose()?;
            let values = (
                id,
                staff,
                second,
                reason,
                currency.code(),
                limits.per_payment.minor_units(),
                limits.per_day.minor_units(),
                limits.per_mandate.minor_units(),
                fee.as_str(),
                levels.as_ref().map(<[i64; 4]>::as_slice),
            );
            tx.run::<ApprovePartner>(values).await?;
        }
        let shop = known.shop.map(|shop: ShopId| shop.to_string());
        let values = (id, shop.as_deref(), staff, second, days);
        tx.run::<ActivatePartner>(values).await?;
        self.first_test_area(tx, id).await?;
        let event = MarketEvent::PartnerApproved(MarketPartnerApproved {
            partner_id: request.partner_id,
        });
        kit_events::write(tx, id, &event).await?;
        Ok(MarketPartnerState::Active)
    }

    /// Refuses an application, or ends a partnership with all its versions.
    async fn end(
        &self,
        tx: &mut Tx<'_>,
        id: &str,
        state: &str,
        decision: &Decision<'_>,
    ) -> Result<MarketPartnerState, Fault> {
        let reason = decision.request.reason_code.as_str();
        let by = (&*decision.staff, Some(&*decision.second));
        tx.run::<EndPartner>((id, by.0, by.1, reason)).await?;
        if matches!(state, "active" | "suspended") {
            tx.all::<PartnerApps>((id,)).await?;
            tx.run::<RetirePartnerRolling>((id, by.0)).await?;
            for (mini_app, number) in tx.all::<RetirePartner>((id,)).await? {
                removed(tx, &mini_app, Some(number), reason).await?;
            }
        }
        let days = i64::from(self.settings.end_refund_days);
        tx.optional::<BeginEnd>((id, days)).await?;
        status_changed(tx, id, MarketPartnerState::Ended, reason).await?;
        Ok(MarketPartnerState::Ended)
    }

    /// The partner of the request must be that of the organisation for which the person acts.
    pub(crate) async fn own_record(
        &self,
        ctx: &mut Context,
        id: &str,
        organisation: PartyId,
    ) -> Result<(), Fault> {
        let row = ctx
            .read_boxed(|rx| Box::pin(async move { rx.optional::<PartnerOwner>((id,)).await }))
            .await?;
        match row {
            Some((party, _)) if party == organisation.to_string() => Ok(()),
            _ => Err(Fault::not_found()),
        }
    }

    pub(crate) async fn record(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetPartner>,
        request: &GetPartnerRequest,
    ) -> Result<GetPartnerResponse, Fault> {
        let id = request.partner_id.to_string();
        let staff = crate::module::is_staff(admitted);
        if !staff {
            let (organisation, _) = self.acting(admitted, "company.partner.view").await?;
            self.own_record(ctx, &id, organisation).await?;
        }
        let id = &id;
        let rows = ctx
            .read_boxed(|rx| Box::pin(async move { rx.all::<PartnerRecord>((id, staff)).await }))
            .await?;
        let json = one_row(rows).ok_or(MarketError::PartnerNotFound)?;
        read_answer(&json)
    }

    pub(crate) async fn contacts(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::PutContacts>,
        request: &PutContactsRequest,
    ) -> Result<PutContactsResponse, Fault> {
        let (organisation, _) = self.acting(admitted, "company.partner.create").await?;
        let once = Once::of(admitted, request)?;
        if let Some(first) = once.first(tx).await? {
            return Ok(first);
        }
        let id = request.partner_id.to_string();
        self.own_partner(tx, &id, organisation).await?;
        let hours = crate::apps::hours(&request.opening_hours)?;
        let values = (
            &*id,
            request.incident_contacts_ref.as_str(),
            request.complaint_channel_ref.as_str(),
            &*hours,
            request.contact_ref.as_ref().map(Code::as_str),
        );
        if tx.run::<PutContacts>(values).await? == 0 {
            return Err(Fault::not_found());
        }
        let answer = PutContactsResponse {
            partner_id: request.partner_id,
        };
        once.keep(tx, &answer).await?;
        Ok(answer)
    }

    pub(crate) async fn list(
        &self,
        ctx: &mut Context,
        request: &ListPartnersRequest,
    ) -> Result<ListPartnersResponse, Fault> {
        let state = request.state.map(crate::MarketPartnerState::code);
        let before = request.review_before.map(|i| i.to_string());
        let after = request.page_token.as_ref().map(|t| t.as_str().to_owned());
        let limit = i64::try_from(PAGE).map_err(|_| Fault::Damaged("page"))?;
        let (before, after) = (before.as_deref(), after.as_deref());
        let rows = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let values = (state, before, after, limit);
                    rx.all::<ListPartners>(values).await
                })
            })
            .await?;
        let last = rows.last().map(|row| row.0.clone());
        let next = last.filter(|_| rows.len() == PAGE);
        let partners = rows
            .iter()
            .map(|row| serde_json::from_str::<serde_json::Value>(&row.1))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| Fault::Damaged("partner"))?;
        let mut answer = serde_json::json!({
            "partners": partners,
            "asOf": self.clock.now().to_string(),
        });
        if let (Some(next), Some(object)) = (next, answer.as_object_mut()) {
            object.insert("nextPageToken".to_owned(), next.into());
        }
        read_answer(&answer.to_string())
    }

    /// The partner of this organisation, locked against a change of its state.
    pub(crate) async fn own_partner(
        &self,
        tx: &mut Tx<'_>,
        id: &str,
        organisation: PartyId,
    ) -> Result<String, Fault> {
        let row = tx.optional::<LockPartner>((id,)).await?;
        match row {
            Some((party, state, ..)) if party == organisation.to_string() => Ok(state),
            _ => Err(Fault::not_found()),
        }
    }
}

fn item(id: &str, party: &str) -> Result<QueueItem, Fault> {
    let text = |t: &str| Code::parse(t).map_err(|_| Fault::Damaged("queue item"));
    Ok(QueueItem {
        id: text(&format!("partner_review:{id}"))?,
        kind: QueueKind::PartnerReview,
        subject_id: EntityRef::parse(id).map_err(|_| Fault::Damaged("partner"))?,
        party_id: Some(PartyId::parse(party).map_err(|_| Fault::Damaged("party"))?),
        priority: QueuePriority::Normal,
        deadline_at: None,
        reason_code: text("application")?,
    })
}
