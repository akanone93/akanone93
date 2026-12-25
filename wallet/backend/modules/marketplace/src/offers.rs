// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Campaigns (`MKT-070`, `MKT-076`): staff put and pause them, persons see those for them,
//! and marketing goes only to those who consent at the time of sending.

use kit_contract::Admitted;
use kit_db::{Cause, Context, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{OfferId, PartyId};
use serde_json::{Value, json};

use crate::module::{one_staff, read_answer, session_party, two_staff};
use crate::once::Once;
use crate::queries::{
    ClaimNotices, ListAllOfferRows, ListOfferRows, OfferReport, PauseOfferOf, PutCampaign,
    RunningAudience,
};
use crate::{
    Audience, Benefit, CouponTerms, Fault, GetOfferReportRequest, GetOfferReportResponse,
    ListAllOffersRequest, ListAllOffersResponse, ListOffersRequest, ListOffersResponse,
    MarketError, MarketModule, MarketOfferState, OfferTerms, PauseOfferRequest, PauseOfferResponse,
    PutOfferRequest, PutOfferResponse, Worth, op,
};

/// Entries of one page.
const PAGE: usize = 100;

/// Movement types that benefits themselves make: no offer may answer to them.
const OWN_MOVEMENTS: [&str; 6] = [
    "promotion_credit",
    "points_earn",
    "points_redeem",
    "refund",
    "reversal",
    "return",
];

impl MarketModule {
    pub(crate) async fn put_offer_of(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::PutOffer>,
        request: &PutOfferRequest,
        new_id: OfferId,
    ) -> Result<PutOfferResponse, Fault> {
        let signed = two_staff(admitted)?;
        let once = Once::of(admitted, request)?;
        self.boundaries.step_boundary(Boundary::new(
            "market.PutOffer",
            "first_answer",
            Moment::BeforeChange,
        ));
        let first = ctx
            .transaction_boxed(Cause::operation("market.PutOffer"), |tx| {
                let once = &once;
                Box::pin(async move { once.first::<PutOfferResponse>(tx).await })
            })
            .await?;
        if let Some(first) = first {
            return Ok(first);
        }
        let terms = self.approved_terms(request).await?;
        let document = self.document(&terms).await?.to_string();
        let id = request.offer_id.unwrap_or(new_id);
        self.boundaries.step_boundary(Boundary::new(
            "market.PutOffer",
            "put_offer",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("market.PutOffer"), |tx| {
            let (once, signed, document) = (&once, &signed, &document);
            Box::pin(async move {
                if let Some(first) = once.first(tx).await? {
                    return Ok(first);
                }
                let answer = campaign(tx, request, id, document, signed).await?;
                once.keep(tx, &answer).await?;
                Ok::<_, Fault>(answer)
            })
        })
        .await
    }

    async fn approved_terms(&self, request: &PutOfferRequest) -> Result<OfferTerms, Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "market.PutOffer",
            "terms",
            Moment::BeforeSending,
        ));
        let terms = self.outside.terms(&request.terms_ref).await?;
        let terms = terms.ok_or(Fault::invalid("terms_ref"))?;
        let currency = terms.budget.currency();
        let fits = match terms.benefit {
            Benefit::Points(_) => currency == self.settings.points_currency,
            _ => currency == terms.min_amount.currency(),
        };
        if !fits || OWN_MOVEMENTS.contains(&terms.movement_type.as_str()) {
            return Err(Fault::invalid("terms_ref"));
        }
        Ok(terms)
    }

    /// The terms as the columns of an offer.
    async fn document(&self, terms: &OfferTerms) -> Result<Value, Fault> {
        let (benefit, worth) = match &terms.benefit {
            Benefit::Cashback(worth) => ("cashback", Some(worth)),
            Benefit::Points(worth) => ("points", Some(worth)),
            Benefit::FreeFee { .. } => ("free_fee", None),
            Benefit::Coupon(worth, _) => ("coupon", Some(worth)),
        };
        let none = Worth {
            fixed: None,
            share_ppm: None,
            cap: None,
        };
        let cap = match terms.benefit {
            Benefit::FreeFee { cap } => cap,
            _ => worth.unwrap_or(&none).cap,
        };
        let tags: Vec<&str> = terms.tags.iter().map(kit_contract::Code::as_str).collect();
        let mut document = json!({
            "level": terms.level.as_ref().map(kit_contract::Code::as_str),
            "segment": terms.segment.as_ref().map(kit_contract::Code::as_str),
            "tags": tags,
            "starts_at": terms.from.to_string(),
            "ends_at": terms.to.to_string(),
            "currency": terms.budget.currency().code(),
            "budget": terms.budget.minor_units(),
            "person_count": terms.person_count,
            "person_amount": terms.person_amount,
            "movement_type": terms.movement_type.as_str(),
            "amount_currency": terms.min_amount.currency().code(),
            "min_amount": terms.min_amount.minor_units(),
            "max_amount": terms.max_amount,
            "benefit": benefit,
            "value": worth.and_then(|w| w.fixed),
            "share_ppm": worth.and_then(|w| w.share_ppm),
            "cap": cap,
            "part_allowed": terms.part_allowed,
            "hold_days": terms.hold_days.unwrap_or(self.settings.benefit_hold_days),
        });
        if let Benefit::Coupon(_, coupon) = &terms.benefit
            && let (Some(all), Value::Object(more)) =
                (document.as_object_mut(), self.coupon_columns(coupon).await?)
        {
            all.extend(more);
        }
        Ok(document)
    }

    /// The coupon terms as columns; a common code goes as its keyed hash.
    async fn coupon_columns(&self, coupon: &CouponTerms) -> Result<Value, Fault> {
        let hash = match &coupon.common_code {
            Some(code) => {
                self.boundaries.step_boundary(Boundary::new(
                    "market.PutOffer",
                    "code_hash",
                    Moment::BeforeSending,
                ));
                Some(self.outside.keyed_hash(code.as_str()).await?)
            }
            None => None,
        };
        let kind = if hash.is_some() { "common" } else { "single" };
        let bearer = if coupon.borne_by_partner {
            "partner"
        } else {
            "institution"
        };
        Ok(json!({
            "coupon_kind": kind,
            "coupon_uses": coupon.uses,
            "coupon_per_person": coupon.per_person,
            "coupon_from": coupon.from.to_string(),
            "coupon_to": coupon.to.to_string(),
            "borne_by": bearer,
            "couponHash": hash.as_ref().map(kit_contract::Hash::as_str),
        }))
    }

    pub(crate) async fn pause(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::PauseOffer>,
        request: &PauseOfferRequest,
    ) -> Result<PauseOfferResponse, Fault> {
        let staff = one_staff(admitted)?;
        let once = Once::of(admitted, request)?;
        if let Some(first) = once.first(tx).await? {
            return Ok(first);
        }
        let id = request.offer_id.to_string();
        let params = (&*id, &*staff, request.reason_code.as_str());
        let row = tx.optional::<PauseOfferOf>(params).await?;
        match &*row.ok_or(Fault::Damaged("offer"))?.0 {
            "PAUSED" => {}
            "NOT_FOUND" => return Err(Fault::not_found()),
            _ => return Err(MarketError::OfferNotAvailable.into()),
        }
        let answer = PauseOfferResponse {
            state: MarketOfferState::Paused,
        };
        once.keep(tx, &answer).await?;
        Ok(answer)
    }

    pub(crate) async fn offers_for(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListOffers>,
        request: &ListOffersRequest,
    ) -> Result<ListOffersResponse, Fault> {
        let person = session_party(admitted)?;
        self.boundaries.step_boundary(Boundary::new(
            "market.ListOffers",
            "audience",
            Moment::BeforeSending,
        ));
        // An unknown person sees only the offers that are for everyone.
        let profile = self.outside.audience_of(person).await?.unwrap_or_default();
        let party = person.to_string();
        let after = request.page_token.as_ref().map(|t| t.as_str().to_owned());
        let limit = i64::try_from(PAGE).map_err(|_| Fault::Damaged("page"))?;
        let rows = ctx
            .read_boxed(|rx| {
                let (party, profile, after) = (&party, &profile, after.as_deref());
                Box::pin(async move {
                    let segments: Vec<&str> = profile.segments.iter().map(String::as_str).collect();
                    let tags: Vec<&str> = profile.tags.iter().map(String::as_str).collect();
                    let level = profile.level.as_deref();
                    let params = (&**party, level, &*segments, &*tags, after, limit);
                    rx.all::<ListOfferRows>(params).await
                })
            })
            .await?;
        self.page("offers", &rows, PAGE)
    }

    pub(crate) async fn all_offers(
        &self,
        ctx: &mut Context,
        request: &ListAllOffersRequest,
    ) -> Result<ListAllOffersResponse, Fault> {
        let after = request.page_token.as_ref().map(|t| t.as_str().to_owned());
        let limit = i64::try_from(PAGE).map_err(|_| Fault::Damaged("page"))?;
        let rows = ctx
            .read_boxed(|rx| {
                let after = after.as_deref();
                Box::pin(async move { rx.all::<ListAllOfferRows>((after, limit)).await })
            })
            .await?;
        self.page("offers", &rows, PAGE)
    }

    pub(crate) async fn offer_report(
        &self,
        ctx: &mut Context,
        request: &GetOfferReportRequest,
    ) -> Result<GetOfferReportResponse, Fault> {
        let id = request.offer_id.to_string();
        let row = ctx
            .read_boxed(|rx| {
                let id = &id;
                Box::pin(async move { rx.optional::<OfferReport>((id,)).await })
            })
            .await?;
        read_answer(&row.ok_or(Fault::not_found())?.0)
    }

    /// Markets a running offer to the next persons of its audience, each at most once, and only
    /// where `consent` says yes right before the sending (`MKT-076`). Returns the person after
    /// whom the next run begins.
    ///
    /// # Errors
    /// Those of the database, and when the audience cannot be read.
    pub async fn announce_offer(
        &self,
        ctx: &mut Context,
        offer: OfferId,
        after: Option<PartyId>,
    ) -> Result<Option<PartyId>, Fault> {
        let id = offer.to_string();
        let row = ctx
            .read_boxed(|rx| {
                let id = &id;
                Box::pin(async move { rx.optional::<RunningAudience>((id,)).await })
            })
            .await?;
        let Some((level, segment, tags)) = row else {
            return Ok(None);
        };
        let audience = Audience {
            level,
            segment,
            tags,
        };
        self.boundaries.step_boundary(Boundary::new(
            "market.announceOffer",
            "audience",
            Moment::BeforeSending,
        ));
        let persons = self.outside.audience_page(&audience, after).await?;
        let texts: Vec<String> = persons.iter().map(ToString::to_string).collect();
        self.boundaries.step_boundary(Boundary::new(
            "market.announceOffer",
            "claim",
            Moment::BeforeChange,
        ));
        let claimed = ctx
            .transaction_boxed(Cause::job("market.announceOffer"), |tx| {
                let (id, texts) = (&id, &texts);
                Box::pin(async move {
                    let texts: Vec<&str> = texts.iter().map(String::as_str).collect();
                    let rows = tx.all::<ClaimNotices>((id, &*texts)).await?;
                    Ok::<_, Fault>(rows)
                })
            })
            .await?;
        for (party,) in claimed {
            let party = PartyId::parse(&party).map_err(|_| Fault::Damaged("party"))?;
            self.boundaries.step_boundary(Boundary::new(
                "market.announceOffer",
                "send",
                Moment::BeforeSending,
            ));
            if self.outside.may_market(party).await == Ok(true) {
                self.outside.market(party, offer).await?;
            }
        }
        Ok(persons.last().copied())
    }
}

/// Writes the offer with the two signatures.
async fn campaign(
    tx: &mut Tx<'_>,
    request: &PutOfferRequest,
    id: OfferId,
    document: &str,
    (first, second): &(String, String),
) -> Result<PutOfferResponse, Fault> {
    let text = id.to_string();
    let partner = request.partner_id.map(|p| p.to_string());
    let params = (
        request.offer_id.is_none(),
        &*text,
        partner.as_deref(),
        request.terms_ref.as_str(),
        document,
        &**first,
        &**second,
    );
    let row = tx.optional::<PutCampaign>(params).await?;
    let (outcome, state) = row.ok_or(Fault::Damaged("offer"))?;
    match &*outcome {
        "OK" => {}
        "NOT_FOUND" => return Err(Fault::not_found()),
        "PARTNER" => return Err(MarketError::PartnerNotFound.into()),
        "ENDED" => return Err(MarketError::OfferNotAvailable.into()),
        _ => return Err(Fault::invalid("terms_ref")),
    }
    let answer = json!({ "offerId": text,
        "state": format!("MARKET_OFFER_STATE_{}", state.unwrap_or_default().to_uppercase()) });
    read_answer(&answer.to_string())
}
