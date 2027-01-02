// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Insurance: products, quote and sale (`SAV-060` to `SAV-062`). The price is that of the
//! stored quote; the premium is reserved before the insurer is asked and booked when it has
//! confirmed the cover.

use kit_db::{Context, RowId};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{PartyId, SavingsId};
use serde_json::json;

use crate::common::{Once, calendar, rid, row};
use crate::deposit_row::verification_code;
use crate::fault::{Fault, NOT_FOUND};
use crate::group_view::{accepted, money_json};
use crate::insurance_row::{Policy, Quote, change, change_told, rows, uuid_of};
use crate::insurer::{CoverState, InsuranceProduct, Offer};
use crate::ports::{MoveKind, Moved, Outside, Transfer, WalletRole};
use crate::queries::{
    ActivatePolicy, EndPolicy, NewPolicy, NewQuote, PoliciesOf, PolicyById, PolicyByKey, QuoteByRef,
};
use crate::rules::{fresh_id, uuid_text};
use crate::tell::SavingsEvent;
use crate::{
    BuyPolicyRequest, BuyPolicyResponse, ListInsuranceProductsRequest,
    ListInsuranceProductsResponse, ListPoliciesRequest, ListPoliciesResponse, QuotePolicyRequest,
    QuotePolicyResponse, SavingsError, SavingsModule, SavingsPolicyBought, SavingsPolicyChanged,
    SavingsQuote,
};

/// The policies of one page.
const PAGE: i64 = 100;

pub(crate) fn code(text: &str) -> Result<kit_contract::Code, Fault> {
    crate::goals::code(text)
}

impl<O: Outside> SavingsModule<O> {
    pub(crate) async fn list_products_flow(
        &self,
        request: ListInsuranceProductsRequest,
    ) -> Result<ListInsuranceProductsResponse, Fault> {
        let found = self.outside.insurance_products().await?;
        let wanted = |p: &&InsuranceProduct| request.currency.is_none_or(|c| c == p.currency);
        let shown = found.iter().filter(wanted).map(|p| {
            accepted(json!({"insurerCode": p.insurer, "productCode": p.product,
                "disclosureVersion": p.disclosure_version, "documentRefs": p.documents,
                "cancellationDays": p.cancellation_days, "renews": p.renews}))
        });
        Ok(ListInsuranceProductsResponse {
            products: shown.collect::<Result<_, _>>()?,
        })
    }

    /// The product as the insurer offers it now.
    async fn product(&self, insurer: &str, product: &str) -> Result<InsuranceProduct, Fault> {
        let found = self.outside.insurance_products().await?;
        let wanted = |p: &InsuranceProduct| p.insurer == insurer && p.product == product;
        let found = found.into_iter().find(wanted);
        found.ok_or(Fault::Own(SavingsError::TermsNotAvailable))
    }

    /// A quote for a customer is kept and can be bought; one for staff is only shown.
    pub(crate) async fn quote_policy_flow(
        &self,
        ctx: &mut Context,
        party: Option<PartyId>,
        request: QuotePolicyRequest,
    ) -> Result<QuotePolicyResponse, Fault> {
        let insured = request.insured_party_id.or(party).ok_or(NOT_FOUND)?;
        if let Some(own) = party {
            // Another person only as the guardian; the answers only as their owner.
            if own != insured && !self.outside.may_act(own, insured).await? {
                return Err(NOT_FOUND);
            }
            if let Some(text) = request.answers_ref
                && !self.outside.owns_text(own, text).await?
            {
                return Err(NOT_FOUND);
            }
        }
        let product = self
            .product(request.insurer_code.as_str(), request.product_code.as_str())
            .await?;
        let asked = self.outside.insurance_quote(
            &product.insurer,
            &product.product,
            insured,
            request.answers_ref,
        );
        let offer = asked.await?.filter(|o| {
            o.premium.currency() == product.currency
                && matches!(o.frequency.as_str(), "daily" | "weekly" | "monthly")
        });
        let offer = offer.ok_or(SavingsError::TermsNotAvailable)?;
        let quote_ref = verification_code(&*self.random);
        if let Some(holder) = party {
            self.keep_quote(ctx, &quote_ref, (holder, insured), &product, &offer)
                .await?;
        }
        Ok(QuotePolicyResponse {
            quote: self.shown_quote(&quote_ref, &product, &offer)?,
        })
    }

    async fn keep_quote(
        &self,
        ctx: &mut Context,
        quote_ref: &str,
        (holder, insured): (PartyId, PartyId),
        product: &InsuranceProduct,
        offer: &Offer,
    ) -> Result<(), Fault> {
        let id = fresh_id(&*self.clock, &*self.random);
        let wanted = json!({"id": uuid_text(*id.as_bytes()), "quote_ref": quote_ref,
            "holder_party": uuid_text(holder.to_bytes()),
            "insured_party": uuid_text(insured.to_bytes()),
            "insurer_code": product.insurer, "product_code": product.product,
            "insurer_quote_ref": offer.quote_ref, "currency": product.currency.code(),
            "premium": offer.premium.minor_units(), "cover": offer.cover.minor_units(),
            "frequency": offer.frequency, "cover_from": offer.starts_on.to_string(),
            "cover_to": offer.ends_on.to_string(),
            "disclosure_version": product.disclosure_version, "renews": product.renews,
            "expires_at": offer.expires_at.to_string()});
        change!(self, ctx, NewQuote, "quote", wanted)?;
        Ok(())
    }

    fn shown_quote(
        &self,
        quote_ref: &str,
        product: &InsuranceProduct,
        offer: &Offer,
    ) -> Result<SavingsQuote, Fault> {
        let settings = self.outside.settings();
        let money = |m: &kit_money::Money| money_json(m.currency().code(), m.minor_units());
        accepted(
            json!({"quoteRef": quote_ref, "insurerCode": product.insurer,
            "productCode": product.product, "premium": money(&offer.premium),
            "frequency": crate::insurance_row::frequency_word(&offer.frequency)?,
            "coverFrom": calendar(offer.starts_on)?.to_string(),
            "coverTo": calendar(offer.ends_on)?.to_string(),
            "disclosureVersion": product.disclosure_version,
            "expiresAt": offer.expires_at.to_string(), "cover": money(&offer.cover),
            "exclusions": offer.exclusions, "arrangerCode": settings.arranger_code,
            "complaintCode": settings.complaint_code}),
        )
    }

    pub(crate) async fn policy(&self, ctx: &mut Context, id: RowId) -> Result<Policy, Fault> {
        let found: Vec<Policy> = rows!(ctx, PolicyById, (id,))?;
        found.into_iter().next().ok_or(NOT_FOUND)
    }

    /// The policy of this person; that of somebody else does not exist.
    pub(crate) async fn own_policy(
        &self,
        ctx: &mut Context,
        party: PartyId,
        id: SavingsId,
    ) -> Result<Policy, Fault> {
        let found = self.policy(ctx, rid!(id)).await?;
        if found.holder()? != party {
            return Err(NOT_FOUND);
        }
        Ok(found)
    }

    pub(crate) async fn list_policies_flow(
        &self,
        ctx: &mut Context,
        party: PartyId,
        request: ListPoliciesRequest,
    ) -> Result<ListPoliciesResponse, Fault> {
        let size = request
            .page_size
            .map_or(PAGE, |s| i64::from(s).clamp(1, PAGE));
        let after = request
            .page_token
            .as_ref()
            .map(|t| row(t.as_str()).ok_or(NOT_FOUND));
        let after = after.transpose()?;
        let found: Vec<Policy> = rows!(ctx, PoliciesOf, (rid!(party), after, size))?;
        let full = i64::try_from(found.len()).is_ok_and(|n| n == size);
        let next = found.last().filter(|_| full);
        let next = next.map(|p| kit_contract::Token::parse(&p.id));
        Ok(ListPoliciesResponse {
            next_page_token: next.transpose().map_err(|_| Fault::Damaged)?,
            policies: found.iter().map(Policy::shown).collect::<Result<_, _>>()?,
        })
    }

    /// Refuses a sale that the quote, the person or the wallet do not allow.
    async fn may_buy(
        &self,
        ctx: &mut Context,
        party: PartyId,
        request: &BuyPolicyRequest,
    ) -> Result<(), Fault> {
        let quote_ref = request.quote_ref.as_str();
        let found: Vec<Quote> = rows!(ctx, QuoteByRef, (quote_ref,))?;
        let quote = found.into_iter().next().ok_or(NOT_FOUND)?;
        if quote.holder_party != uuid_text(party.to_bytes()) {
            return Err(NOT_FOUND);
        }
        let wallet = self.facts(request.source_wallet_id).await?;
        if wallet.owner != party || wallet.role != WalletRole::Own {
            return Err(NOT_FOUND);
        }
        let ended = self.has_passed(&quote.expires_at)?;
        let product = self
            .product(&quote.insurer_code, &quote.product_code)
            .await?;
        if ended || product.disclosure_version != quote.disclosure_version {
            return Err(SavingsError::InsuranceQuoteExpired.into());
        }
        if request.disclosure_version != quote.disclosure_version
            || wallet.currency.code() != quote.currency
            || !self.outside.may_take_part(party).await?
        {
            return Err(GeneralError::NotAllowed.into());
        }
        Ok(())
    }

    pub(crate) async fn buy_policy_flow(
        &self,
        ctx: &mut Context,
        once: &Once,
        party: PartyId,
        request: BuyPolicyRequest,
    ) -> Result<BuyPolicyResponse, Fault> {
        let key = once.request_key();
        let begun: Vec<Policy> = rows!(ctx, PolicyByKey, (key.as_str(),))?;
        let id = match begun.first() {
            Some(p) if p.request_content != once.content => {
                return Err(GeneralError::KeyReused.into());
            }
            Some(p) => p.id()?,
            None => self.sell(ctx, once, party, &request).await?,
        };
        let stored = self.policy(ctx, rid!(id)).await?;
        self.drive_sale(ctx, &stored)
            .await
            .map_err(|_| Fault::Pending(id))?;
        // Renewal needs an approval of its own (`SetAutoRenew`), never that of the sale.
        let answer = BuyPolicyResponse {
            policy: self.policy(ctx, rid!(id)).await?.shown()?,
        };
        self.kept(ctx, once, answer).await
    }

    async fn sell(
        &self,
        ctx: &mut Context,
        once: &Once,
        party: PartyId,
        request: &BuyPolicyRequest,
    ) -> Result<SavingsId, Fault> {
        self.may_buy(ctx, party, request).await?;
        let id = SavingsId::new(&*self.clock, &*self.random);
        let wanted = json!({"id": uuid_of(id), "quote_ref": request.quote_ref.as_str(),
            "holder": uuid_text(party.to_bytes()),
            "disclosure": request.disclosure_version,
            "source": uuid_text(request.source_wallet_id.to_bytes()),
            "now": self.clock.now().to_string(), "key": once.request_key(),
            "content": once.content});
        match change!(self, ctx, NewPolicy, "policy", wanted)?.as_str() {
            "OTHER" => Err(GeneralError::KeyReused.into()),
            "EXPIRED" | "USED" => Err(SavingsError::InsuranceQuoteExpired.into()),
            "NONE" => Err(NOT_FOUND),
            made => row(made)
                .and_then(|r| SavingsId::from_bytes(*r.as_bytes()).ok())
                .ok_or(Fault::Damaged),
        }
    }

    /// The transfer of one premium; its key is that of policy and due date.
    pub(crate) fn premium_transfer(p: &Policy, due: jiff::civil::Date) -> Result<Transfer, Fault> {
        Ok(Transfer {
            key: format!("premium:{}:{due}", p.id),
            kind: MoveKind::PartnerPayment,
            from: Some(p.source()?),
            to: None,
            object: p.id()?,
            group: None,
            amount: p.premium()?,
            interest: p.money(0)?,
            tax: p.money(0)?,
        })
    }

    fn insurance_step(&self, step: &'static str, moment: Moment) {
        self.boundaries
            .step_boundary(Boundary::new("Insurance", step, moment));
    }

    /// Carries a sale on: reserve, ask the insurer, buy only what it has not heard of, book
    /// only what it has confirmed at the price of the quote. A quote that has run out buys
    /// nothing.
    pub(crate) async fn drive_sale(&self, ctx: &mut Context, p: &Policy) -> Result<(), Fault> {
        if p.state != "buying" {
            return Ok(());
        }
        let transfer = Self::premium_transfer(p, p.cover_from()?)?;
        let booked = self.outside.outcome(&transfer.key).await?;
        if matches!(booked, Some(Moved::Refused | Moved::Stopped)) {
            return self.reject(ctx, p).await;
        }
        if booked.is_none() {
            self.insurance_step("reserve", Moment::BeforeSending);
            if !self.outside.reserve(&transfer).await? {
                return self.reject(ctx, p).await;
            }
        }
        let id = p.id()?;
        let mut cover = self.outside.insurance_get(id).await?;
        if cover.state == CoverState::Absent {
            if self.quote_has_ended(ctx, p).await? {
                self.outside.release(&transfer.key).await?;
                return self.reject(ctx, p).await;
            }
            self.insurance_step("buy", Moment::BeforeSending);
            let asked = self
                .outside
                .insurance_buy(id, &p.insurer_quote_ref, p.insured()?);
            cover = asked.await?;
            self.insurance_step("buy", Moment::BeforeStoring);
        }
        match cover.state {
            CoverState::Active if cover.premium == p.premium()? => {}
            CoverState::Refused => {
                self.outside.release(&transfer.key).await?;
                return self.reject(ctx, p).await;
            }
            CoverState::Checking | CoverState::Absent => return Ok(()),
            // Another price, or a state that a new sale cannot have: a person looks.
            _ => return Ok(self.outside.tell_staff(id).await?),
        }
        if booked.is_none() {
            self.insurance_step("book", Moment::BeforeSending);
            let moved = self.outside.submit(&transfer).await?;
            self.insurance_step("book", Moment::BeforeStoring);
            if matches!(moved, Moved::Refused | Moved::Stopped) {
                return Ok(self.outside.tell_staff(id).await?);
            }
        }
        let event = SavingsEvent::PolicyBought(SavingsPolicyBought {
            party_ids: vec![p.holder()?],
            policy_id: id,
            state: code("active")?,
        });
        let args = json!({"id": p.id, "covered_until": cover.covered_until.to_string(),
            "next": cover.next_premium_on.map(|d| d.to_string()),
            "free_until": cover.free_cancel_until.to_string()});
        change_told!(self, ctx, ActivatePolicy, "activate", args, id, event)?;
        Ok(())
    }

    async fn quote_has_ended(&self, ctx: &mut Context, p: &Policy) -> Result<bool, Fault> {
        let found: Vec<Quote> = rows!(ctx, crate::queries::QuoteOfPolicy, (rid!(p.id()?),))?;
        let quote = found.first().ok_or(Fault::Damaged)?;
        self.has_passed(&quote.expires_at)
    }

    /// Whether this time of the database has come.
    fn has_passed(&self, time: &str) -> Result<bool, Fault> {
        let time: jiff::Timestamp = time.parse().map_err(|_| Fault::Damaged)?;
        Ok(time.as_millisecond() <= self.clock.now().unix_millis())
    }

    async fn reject(&self, ctx: &mut Context, p: &Policy) -> Result<(), Fault> {
        self.end_policy(ctx, p, "buying", "rejected").await
    }

    /// Ends a policy once and tells of it.
    pub(crate) async fn end_policy(
        &self,
        ctx: &mut Context,
        p: &Policy,
        from: &str,
        to: &str,
    ) -> Result<(), Fault> {
        let id = p.id()?;
        let event = SavingsEvent::PolicyChanged(SavingsPolicyChanged {
            party_ids: vec![p.holder()?],
            policy_id: id,
            state: code(to)?,
        });
        let args = json!({"id": p.id, "from": from, "to": to,
            "today": self.outside.today().to_string()});
        change_told!(self, ctx, EndPolicy, "end", args, id, event)?;
        Ok(())
    }
}
