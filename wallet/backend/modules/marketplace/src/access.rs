// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Granting and ending access to data (`MKT-030`, `MKT-036`).

use std::collections::BTreeMap;

use kit_contract::{Admitted, Declared, Wire};
use kit_db::{Cause, Context, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{PartnerId, PartyId};

use crate::module::{is_staff, read_answer, session_party};
use crate::once::Once;
use crate::queries::{
    AddNotice, CodeContent, ConfirmDeletionOf, DataRequests, DeletingPartner, EndAccess,
    ListAccessOf, MakeCode, OverdueDeletions,
};
use crate::server::letters;
use crate::{
    Alert, ConfirmDeletionRequest, ConfirmDeletionResponse, Fault, ListAccessRequest,
    ListAccessResponse, ListDataRequestsRequest, ListDataRequestsResponse, MarketAccessRemoved,
    MarketDeletionOverdue, MarketError, MarketEvent, MarketModule, MarketScope,
    RequestScopesRequest, RequestScopesResponse, op,
};

/// Entries of one page.
const PAGE: usize = 100;

fn words(scopes: &[MarketScope]) -> Vec<&'static str> {
    scopes.iter().map(|s| s.code()).collect()
}

pub(crate) fn scopes_of(words: &[String]) -> Result<Vec<MarketScope>, Fault> {
    let of = |word: &String| MarketScope::of(word).ok_or(Fault::Damaged("scope"));
    words.iter().map(of).collect()
}

/// Publishes that access ended and leaves the notice for the partner.
pub(crate) async fn removed(
    tx: &mut Tx<'_>,
    party: PartyId,
    partner: &str,
    ended: &[(String, String)],
) -> Result<(), Fault> {
    let Some((_, number)) = ended.first() else {
        return Ok(());
    };
    let words: Vec<String> = ended.iter().map(|row| row.0.clone()).collect();
    let event = MarketEvent::AccessRemoved(MarketAccessRemoved {
        party_id: party,
        partner_id: PartnerId::parse(partner).map_err(|_| Fault::Damaged("partner"))?,
        scopes: scopes_of(&words)?,
    });
    kit_events::write(tx, &party.to_string(), &event).await?;
    tx.run::<AddNotice>((partner, "deletion", number, "access_removed"))
        .await?;
    Ok(())
}

impl MarketModule {
    pub(crate) async fn scopes(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::RequestScopes>,
        request: &RequestScopesRequest,
    ) -> Result<RequestScopesResponse, Fault> {
        let person = session_party(admitted)?;
        let scope = admitted.scope().ok_or(Fault::invalid("idempotency_key"))?;
        let content = request.write().to_string();
        let party = person.to_string();
        let earlier = ctx
            .read_boxed(|rx| {
                let (party, key, content) = (&party, &scope.key, &content);
                Box::pin(async move { rx.optional::<CodeContent>((party, key, content)).await })
            })
            .await?;
        if earlier.is_some_and(|row| !row.0) {
            return Err(Fault::General(GeneralError::KeyReused));
        }
        let mut wanted = request.scopes.clone();
        wanted.sort_unstable();
        wanted.dedup();
        if wanted.is_empty() {
            return Err(Fault::invalid("scopes"));
        }
        let partner = self.may_grant(ctx, person, request, &wanted).await?;
        let mut consents = Vec::new();
        for one in &wanted {
            self.boundaries.step_boundary(Boundary::new(
                "market.RequestScopes",
                "record_consent",
                Moment::BeforeSending,
            ));
            let given = self.outside.give(person, partner, *one, &scope.key).await?;
            consents.push(given);
        }
        let number = letters(&*self.random, 26);
        self.boundaries.step_boundary(Boundary::new(
            "market.RequestScopes",
            "make_code",
            Moment::BeforeChange,
        ));
        let app = request.mini_app_id.to_string();
        let version = i64::from(request.version_number);
        let life = i64::from(self.settings.code_seconds);
        ctx.transaction_boxed(Cause::operation("market.RequestScopes"), |tx| {
            let (party, app, key, content) = (&party, &app, &scope.key, &content);
            let (wanted, consents, number) = (words(&wanted), &consents, &number);
            Box::pin(async move {
                let consents: Vec<&str> = consents.iter().map(String::as_str).collect();
                let values = (
                    &**party,
                    &**app,
                    version,
                    &*wanted,
                    &*consents,
                    &*self.secret,
                    &**key,
                    &**content,
                    life,
                    &**number,
                );
                let row = tx.optional::<MakeCode>(values).await?;
                match row.ok_or(Fault::Damaged("code"))? {
                    (outcome, Some(code), Some(expires)) if outcome == "OK" => read_answer(
                        &serde_json::json!({ "code": code, "expiresAt": expires }).to_string(),
                    ),
                    (outcome, ..) if outcome == "KEY_REUSED" => {
                        Err(Fault::General(GeneralError::KeyReused))
                    }
                    (outcome, ..) if outcome == "USED" => Err(MarketError::CodeInvalid.into()),
                    _ => Err(Fault::changed()),
                }
            })
        })
        .await
    }

    /// The partner of the mini app, if this customer may grant these scopes to it now.
    async fn may_grant(
        &self,
        ctx: &mut Context,
        person: PartyId,
        request: &RequestScopesRequest,
        wanted: &[MarketScope],
    ) -> Result<PartnerId, Fault> {
        let app = request.mini_app_id.to_string();
        self.boundaries.step_boundary(Boundary::new(
            "market.RequestScopes",
            "gate",
            Moment::BeforeChange,
        ));
        let offer = ctx
            .transaction_boxed(Cause::operation("market.RequestScopes"), |tx| {
                let app = &app;
                Box::pin(async move { self.offered(tx, app, person).await })
            })
            .await?;
        if u32::try_from(offer.number).ok() != Some(request.version_number) {
            return Err(MarketError::VersionNotApproved.into());
        }
        let approved = |one: &MarketScope| offer.scopes.iter().any(|s| s == one.code());
        if !wanted.iter().all(approved) {
            return Err(MarketError::ScopeNotAllowed.into());
        }
        let limit = u32::try_from(offer.age_limit).map_err(|_| Fault::Damaged("age limit"))?;
        self.boundaries.step_boundary(Boundary::new(
            "market.RequestScopes",
            "customer",
            Moment::BeforeSending,
        ));
        if limit > 0
            && self
                .outside
                .age(person)
                .await?
                .is_none_or(|age| age < limit)
        {
            return Err(MarketError::AgeLimit.into());
        }
        if !self.outside.in_order(person).await? {
            return Err(Fault::not_allowed());
        }
        PartnerId::parse(&offer.partner).map_err(|_| Fault::Damaged("partner"))
    }

    pub(crate) async fn deleted(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::ConfirmDeletion>,
        request: &ConfirmDeletionRequest,
    ) -> Result<ConfirmDeletionResponse, Fault> {
        // An ended partner still confirms, for as long as its keys live (`MKT-123`).
        let whom = admitted.principal().acting_for();
        let whom = whom.ok_or(Fault::not_allowed())?.whom().to_string();
        let customer = request.customer_no.as_str();
        let ended = tx.optional::<DeletingPartner>((&whom, customer)).await?;
        let partner = match ended {
            Some((partner,)) => partner,
            None => self.calling_in(tx, admitted).await?,
        };
        let once = Once::of(admitted, request)?;
        if let Some(first) = once.first(tx).await? {
            return Ok(first);
        }
        let values = (&*partner, customer);
        let row = tx.optional::<ConfirmDeletionOf>(values).await?;
        if row.is_none_or(|row| row.0 != "DONE") {
            return Err(Fault::not_found());
        }
        let answer = ConfirmDeletionResponse {};
        once.keep(tx, &answer).await?;
        Ok(answer)
    }

    pub(crate) async fn accesses<O: Declared>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<O>,
        request: &ListAccessRequest,
    ) -> Result<ListAccessResponse, Fault> {
        let party = if is_staff(admitted) {
            request.party_id.ok_or(Fault::invalid("party_id"))?
        } else {
            let own = session_party(admitted)?;
            if request.party_id.is_some_and(|asked| asked != own) {
                return Err(Fault::not_found());
            }
            own
        };
        let party = party.to_string();
        let rows = ctx
            .read_boxed(|rx| {
                let party = &party;
                Box::pin(async move { rx.all::<ListAccessOf>((party,)).await })
            })
            .await?;
        let access: Vec<_> = rows.into_iter().map(|row| row.0).collect();
        read_answer(&format!("{{\"access\":[{}]}}", access.join(",")))
    }

    pub(crate) async fn data_requests(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListDataRequests>,
        request: &ListDataRequestsRequest,
    ) -> Result<ListDataRequestsResponse, Fault> {
        let partner = request.partner_id.to_string();
        self.may_read(ctx, admitted, &partner).await?;
        let after = request.page_token.as_ref().map(|t| t.as_str().to_owned());
        let limit = i64::try_from(PAGE).map_err(|_| Fault::Damaged("page"))?;
        let rows = ctx
            .read_boxed(|rx| {
                let (partner, after) = (&partner, after.as_deref());
                Box::pin(async move { rx.all::<DataRequests>((partner, after, limit)).await })
            })
            .await?;
        self.page("requests", &rows, PAGE)
    }

    /// `consent` says that a person has withdrawn a consent for this partner. Each scope for
    /// which no consent holds any more ends; one that another record still covers stays.
    ///
    /// # Errors
    /// No answer of `consent`, or those of the database; the event is then delivered again.
    pub async fn consent_ended(
        &self,
        ctx: &mut Context,
        person: PartyId,
        partner: PartnerId,
    ) -> Result<(), Fault> {
        let mut gone = Vec::new();
        for one in MarketScope::ALL {
            if !self.outside.consented(person, partner, *one).await? {
                gone.push(*one);
            }
        }
        if gone.is_empty() {
            return Ok(());
        }
        self.consent_withdrawn(ctx, person, partner, &gone).await
    }

    /// Takes `consent.withdrawn` for `partner_share` (`MKT-036`): further use is refused at
    /// once and the partner is told. A repeat changes nothing.
    ///
    /// # Errors
    /// Those of the database.
    pub async fn consent_withdrawn(
        &self,
        ctx: &mut Context,
        person: PartyId,
        partner: PartnerId,
        scopes: &[MarketScope],
    ) -> Result<(), Fault> {
        let (party, partner) = (person.to_string(), partner.to_string());
        let days = i64::from(self.settings.deletion_days);
        self.boundaries.step_boundary(Boundary::new(
            "market.consentWithdrawn",
            "end",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::event("market.consentWithdrawn"), |tx| {
            let (party, partner, scopes) = (&party, &partner, words(scopes));
            Box::pin(async move {
                let values = (&**party, &**partner, None, &*scopes, days);
                let ended = tx.all::<EndAccess>(values).await?;
                removed(tx, person, partner, &ended).await
            })
        })
        .await?;
        self.send_notices(ctx).await?;
        Ok(())
    }

    /// Marks the deletions that were not confirmed in time, at most 100 in one run, alerts
    /// staff, who may suspend the partner, and says how many.
    ///
    /// # Errors
    /// Those of the database.
    pub async fn deletions_due(&self, ctx: &mut Context) -> Result<usize, Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "market.deletionDue",
            "mark",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::job("market.deletionDue"), |tx| {
            Box::pin(async move {
                let rows = tx.all::<OverdueDeletions>((100,)).await?;
                let mut counts = BTreeMap::<String, u64>::new();
                for (partner,) in &rows {
                    let count = counts.entry(partner.clone()).or_default();
                    *count = count.saturating_add(1);
                }
                for (partner, count) in counts {
                    let id = PartnerId::parse(&partner).map_err(|_| Fault::Damaged("partner"))?;
                    let event = MarketEvent::DeletionOverdue(MarketDeletionOverdue {
                        partner_id: id,
                        count,
                    });
                    kit_events::write(tx, &partner, &event).await?;
                    let alert = Alert {
                        reason: "deletion_overdue",
                        subject: partner,
                    };
                    self.company.alert(tx, alert).await?;
                }
                Ok::<_, Fault>(rows.len())
            })
        })
        .await
    }
}
