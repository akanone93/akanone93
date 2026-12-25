// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Term deposits as the customer sees and asks for them (`SAV-030`, `SAV-033`, `SAV-034`,
//! `SAV-038`, `SAV-070`). Rate and terms are fixed at opening.

use jiff::ToSpan;
use jiff::civil::Date;
use kit_db::{Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{PartyId, SavingsId};
use kit_money::{Money, Ppm};
use serde_json::json;

use crate::common::{Once, calendar, date, id, read_row, rid, row};
use crate::deposit_row::{
    Deposit, business, choice_word, day_count_word, fixed_accrual, rate_for, state_of,
    verification_code,
};
use crate::fault::{Fault, NOT_FOUND};
use crate::ports::{Outside, WalletRole};
use crate::queries::{
    ChooseMaturity, ClaimClosing, DepositByCode, DepositById, DepositByKey, DepositsOf, NewDeposit,
};
use crate::rules::{fresh_id, uuid_text};
use crate::{
    CloseDepositRequest, CloseDepositResponse, GetDepositResponse, ListDepositTermsRequest,
    ListDepositTermsResponse, ListDepositsRequest, ListDepositsResponse, OpenDepositRequest,
    OpenDepositResponse, ProductTerms, SavingsClosing, SavingsDeposit, SavingsDepositTerm,
    SavingsError, SavingsMaturityChoice, SavingsModule, SetMaturityChoiceRequest,
    SetMaturityChoiceResponse, VerifyCertificateResponse, posting,
};

impl<O: Outside> SavingsModule<O> {
    pub(crate) async fn deposit(&self, ctx: &mut Context, id: RowId) -> Result<Deposit, Fault> {
        let found = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.optional::<DepositById>((id,)).await?) })
            })
            .await?;
        read_row(&found.ok_or(NOT_FOUND)?.0)
    }

    pub(crate) fn shown_deposit(&self, d: &Deposit) -> Result<SavingsDeposit, Fault> {
        let token = |t: &str| kit_contract::Token::parse(t).map_err(|_| Fault::Damaged);
        let reference = d
            .certificate_ref
            .as_deref()
            .map(kit_contract::UuidText::parse);
        Ok(SavingsDeposit {
            id: d.id()?,
            owner_party_id: d.owner()?,
            source_wallet_id: id!(kit_ids::WalletId, &d.source_wallet)?,
            amount: d.money(d.amount)?,
            remaining: d.money(d.remaining)?,
            rate: Ppm::new(d.rate_ppm).map_err(|_| Fault::Damaged)?,
            terms_version: d.terms_version,
            product_code: crate::goals::code(&d.product_code)?,
            term_days: d.term_days,
            opened_on: business(&d.opened_on)?,
            matures_on: calendar(date(&d.matures_on)?)?,
            maturity_choice: match d.choice.as_str() {
                "pay_out" => SavingsMaturityChoice::PayOut,
                "renew_principal" => SavingsMaturityChoice::RenewPrincipal,
                "renew_all" => SavingsMaturityChoice::RenewAll,
                _ => return Err(Fault::Damaged),
            },
            certificate_ref: reference.transpose().map_err(|_| Fault::Damaged)?,
            verification_code: Some(token(&d.verification_code)?),
            state: state_of(&d.state)?,
            protection: self.protection(&d.product_code)?,
        })
    }

    pub(crate) fn list_terms_flow(
        &self,
        request: &ListDepositTermsRequest,
    ) -> Result<ListDepositTermsResponse, Fault> {
        let settings = self.outside.settings();
        let today = self.outside.today();
        let mut products: Vec<&str> = settings.terms.iter().map(|t| t.product.as_str()).collect();
        products.sort_unstable();
        products.dedup();
        let mut terms = Vec::new();
        let current = products.iter().filter_map(|p| settings.current(p, today));
        for t in current.filter(|t| !t.islamic && t.currency == request.currency) {
            let wanted = |d: &u32| request.term_days.is_none_or(|w| w == *d);
            for days in t.term_days.iter().copied().filter(wanted) {
                terms.push(self.offer(t, days, request.amount, today)?);
            }
        }
        Ok(ListDepositTermsResponse { terms })
    }

    /// One offer with what it would earn for the named amount (`SAV-030`).
    fn offer(
        &self,
        t: &ProductTerms,
        days: u32,
        amount: Option<Money>,
        today: Date,
    ) -> Result<SavingsDepositTerm, Fault> {
        let money = |units| Money::new(t.currency, units);
        let amount = amount.filter(|a| a.currency() == t.currency);
        let amount = amount.map(Money::minor_units);
        let amount = amount.filter(|a| (t.minimum..=t.maximum).contains(a));
        let rate = rate_for(t, amount.unwrap_or(t.minimum)).ok_or(Fault::Damaged)?;
        let ends = today.checked_add(i64::from(days).days());
        let ends = ends.map_err(|_| Fault::Damaged)?;
        let expected = amount.map(|amount| {
            let decimals = t.currency.decimals();
            let accrued = fixed_accrual(amount, rate, decimals, t.day_count, today, ends);
            let due = posting(accrued.ok_or(Fault::Damaged)?, 0, decimals, t.tax_ppm);
            let due = due.map_err(|_| Fault::Damaged)?;
            Ok::<_, Fault>(due.map_or((0, 0), |d| (d.gross, d.tax)))
        });
        let expected = expected.transpose()?;
        let ppm = |p| Ppm::new(p).map_err(|_| Fault::Damaged);
        Ok(SavingsDepositTerm {
            product_code: crate::goals::code(&t.product)?,
            terms_version: t.version,
            term_days: days,
            minimum: money(t.minimum),
            maximum: money(t.maximum),
            rate: ppm(rate)?,
            expected_interest: expected.map(|e| money(e.0)),
            expected_tax: expected.map(|e| money(e.1)),
            matures_on: Some(calendar(ends)?),
            early_rate: ppm(t.early_rate_ppm.min(rate))?,
            partial_allowed: t.partial_allowed,
            default_choice: SavingsMaturityChoice::PayOut,
            protection: self.protection(&t.product)?,
        })
    }

    /// The row of a new deposit, only for exactly what was shown.
    async fn new_row(
        &self,
        once: &Once,
        party: PartyId,
        r: &OpenDepositRequest,
    ) -> Result<String, Fault> {
        let settings = self.outside.settings();
        let today = self.outside.today();
        let amount = r.amount.minor_units();
        let terms = settings.current(r.product_code.as_str(), today);
        let offered = terms.filter(|t| {
            !t.islamic
                && t.version == r.terms_version
                && t.currency == r.amount.currency()
                && t.term_days.contains(&r.term_days)
                && (t.minimum..=t.maximum).contains(&amount)
                && rate_for(t, amount) == Some(r.rate.parts())
                && (!settings.connected || r.maturity_choice == SavingsMaturityChoice::PayOut)
        });
        let t = offered.ok_or(SavingsError::TermsNotAvailable)?;
        let wallet = self.facts(r.source_wallet_id).await?;
        if wallet.owner != party || wallet.role != WalletRole::Own {
            return Err(NOT_FOUND);
        }
        if wallet.currency != t.currency {
            return Err(GeneralError::NotAllowed.into());
        }
        let ends = today.checked_add(i64::from(r.term_days).days());
        let ends = ends.map_err(|_| Fault::Damaged)?;
        let id = fresh_id(&*self.clock, &*self.random);
        let text = |id: RowId| uuid_text(*id.as_bytes());
        Ok(json!({"id": text(id), "owner_party": text(rid!(party)),
            "source_wallet": text(rid!(r.source_wallet_id)), "currency": t.currency.code(),
            "amount": amount, "rate_ppm": r.rate.parts(),
            "early_rate_ppm": t.early_rate_ppm.min(r.rate.parts()), "tax_ppm": t.tax_ppm,
            "day_count": day_count_word(t.day_count), "partial_allowed": t.partial_allowed,
            "minimum": t.minimum, "terms_version": t.version,
            "product_code": r.product_code.as_str(), "term_days": r.term_days,
            "opened_on": today.to_string(), "matures_on": ends.to_string(),
            "choice": choice_word(r.maturity_choice), "connected": settings.connected,
            "request_key": once.request_key(), "request_content": once.content,
            "verification_code": verification_code(&*self.random)})
        .to_string())
    }

    pub(crate) async fn open_deposit_flow(
        &self,
        ctx: &mut Context,
        once: &Once,
        party: PartyId,
        request: OpenDepositRequest,
    ) -> Result<OpenDepositResponse, Fault> {
        // A repeat completes what it began, whatever the terms say by now.
        if let Some(begun) = self.begun(ctx, once).await? {
            return self.finish_opening(ctx, once, begun).await;
        }
        let wanted = self.new_row(once, party, &request).await?;
        self.boundaries
            .step_boundary(Boundary::new("OpenDeposit", "insert", Moment::BeforeChange));
        let made = ctx
            .transaction_boxed(Cause::operation("savings.OpenDeposit"), |tx| {
                let wanted = &wanted;
                Box::pin(
                    async move { Ok::<_, Fault>(tx.optional::<NewDeposit>((&**wanted,)).await?) },
                )
            })
            .await?;
        let (made,) = made.ok_or(Fault::Damaged)?;
        if made == "OTHER" {
            return Err(GeneralError::KeyReused.into());
        }
        let id = row(&made).ok_or(Fault::Damaged)?;
        self.finish_opening(ctx, once, id).await
    }

    /// The deposit that this request has made already.
    async fn begun(&self, ctx: &mut Context, once: &Once) -> Result<Option<RowId>, Fault> {
        let key = once.request_key();
        let found = ctx
            .read_boxed(|rx| {
                let key = &key;
                Box::pin(async move {
                    Ok::<_, Fault>(rx.optional::<DepositByKey>((key.as_str(),)).await?)
                })
            })
            .await?;
        let Some((text,)) = found else {
            return Ok(None);
        };
        let d: Deposit = read_row(&text)?;
        if d.request_content != once.content {
            return Err(GeneralError::KeyReused.into());
        }
        Ok(Some(rid!(d.id()?)))
    }

    async fn finish_opening(
        &self,
        ctx: &mut Context,
        once: &Once,
        id: RowId,
    ) -> Result<OpenDepositResponse, Fault> {
        let stored = self.deposit(ctx, id).await?;
        let pending = stored.id()?;
        self.drive(ctx, &stored)
            .await
            .map_err(|_| Fault::Pending(pending))?;
        let now = self.deposit(ctx, id).await?;
        if now.state == "opening" {
            return Err(Fault::Pending(pending));
        }
        let answer = OpenDepositResponse {
            deposit: self.shown_deposit(&now)?,
        };
        self.kept(ctx, once, answer).await
    }

    /// What closing this much today would give (`SAV-038`, `SAV-070`).
    pub(crate) fn closing(
        &self,
        d: &Deposit,
        amount: i64,
    ) -> Result<(SavingsClosing, i64, i64), Fault> {
        let today = self.outside.today();
        let days = self.outside.settings().cooling_off_days;
        let until = date(&d.opened_on)?.checked_add(i64::from(days).days());
        let cooling = today < until.map_err(|_| Fault::Damaged)?;
        let (full, _) = d.interest(amount, d.rate_ppm, today)?;
        let (early, tax) = if cooling {
            (0, 0)
        } else {
            d.interest(amount, d.early_rate_ppm, today)?
        };
        let received = amount.checked_add(early).and_then(|v| v.checked_sub(tax));
        let shown = SavingsClosing {
            interest_earned: d.money(full)?,
            interest_lost: d.money(full.saturating_sub(early))?,
            amount_received: d.money(received.ok_or(Fault::Damaged)?)?,
            tax: d.money(tax)?,
            cooling_off: cooling,
        };
        Ok((shown, early, tax))
    }

    /// The part of a deposit that a request names, refused where the terms forbid it.
    fn part_of(d: &Deposit, named: Option<Money>) -> Result<i64, Fault> {
        let Some(named) = named else {
            return Ok(d.remaining);
        };
        let units = named.minor_units();
        if named.currency().code() != d.currency || units <= 0 {
            return Err(GeneralError::NotAllowed.into());
        }
        let rest = d.remaining.checked_sub(units).ok_or(Fault::Damaged)?;
        if rest < 0 || rest > 0 && (!d.partial_allowed || rest < d.minimum) {
            return Err(SavingsError::PartialNotAllowed.into());
        }
        Ok(units)
    }

    pub(crate) async fn close_deposit_flow(
        &self,
        ctx: &mut Context,
        once: &Once,
        party: PartyId,
        request: CloseDepositRequest,
    ) -> Result<CloseDepositResponse, Fault> {
        let id = rid!(request.deposit_id);
        let d = self.deposit(ctx, id).await?;
        if d.owner()? != party {
            return Err(NOT_FOUND);
        }
        let key = once.request_key();
        if d.close_key.as_deref() == Some(key.as_str()) && d.state != "closing" {
            let answer = self.booked(&d)?;
            return self.kept(ctx, once, answer).await;
        }
        if d.state != "open" && d.state != "closing" {
            return Err(SavingsError::DepositState.into());
        }
        let source = id!(kit_ids::WalletId, &d.source_wallet)?;
        if !self.facts(source).await?.can_receive {
            return Err(GeneralError::NotAllowed.into());
        }
        let amount = if d.state == "open" {
            Self::part_of(&d, request.amount)?
        } else {
            d.close_amount.ok_or(Fault::Damaged)?
        };
        let (shown, interest, tax) = self.closing(&d, amount)?;
        let today = self.outside.today().to_string();
        self.boundaries
            .step_boundary(Boundary::new("CloseDeposit", "claim", Moment::BeforeChange));
        let word = ctx
            .transaction_boxed(Cause::operation("savings.CloseDeposit"), |tx| {
                let (key, today) = (&key, &today);
                Box::pin(async move {
                    let params = (id, &**key, amount, interest, tax, today.as_str());
                    Ok::<_, Fault>(tx.optional::<ClaimClosing>(params).await?)
                })
            })
            .await?;
        match word.ok_or(Fault::Damaged)?.0.as_str() {
            "CLAIMED" | "AGAIN" => {}
            "STATE" => return Err(SavingsError::DepositState.into()),
            "PARTIAL" => return Err(SavingsError::PartialNotAllowed.into()),
            _ => return Err(Fault::Damaged),
        }
        let pending = Fault::Pending(request.deposit_id);
        let claimed = self.deposit(ctx, id).await?;
        if self.drive(ctx, &claimed).await.is_err() {
            return Err(pending);
        }
        let now = self.deposit(ctx, id).await?;
        if now.state == "closing" {
            return Err(pending);
        }
        if now.close_key.is_none() {
            // The movement was refused: nothing has been closed.
            return Err(GeneralError::NotAllowed.into());
        }
        let answer = CloseDepositResponse {
            deposit: self.shown_deposit(&now)?,
            closing: shown,
        };
        self.kept(ctx, once, answer).await
    }

    /// The answer of a closing that is booked, from what was stored for it.
    fn booked(&self, d: &Deposit) -> Result<CloseDepositResponse, Fault> {
        let parts = (d.close_amount, d.close_interest, d.close_tax);
        let (Some(amount), Some(interest), Some(tax)) = parts else {
            return Err(Fault::Damaged);
        };
        let (mut closing, _, _) = self.closing(d, amount)?;
        let received = amount
            .checked_add(interest)
            .and_then(|v| v.checked_sub(tax));
        closing.amount_received = d.money(received.ok_or(Fault::Damaged)?)?;
        closing.tax = d.money(tax)?;
        Ok(CloseDepositResponse {
            deposit: self.shown_deposit(d)?,
            closing,
        })
    }

    pub(crate) async fn set_choice_flow(
        &self,
        tx: &mut Tx<'_>,
        party: PartyId,
        request: &SetMaturityChoiceRequest,
    ) -> Result<SetMaturityChoiceResponse, Fault> {
        let id = rid!(request.deposit_id);
        let found = tx.optional::<crate::queries::DepositInTx>((id,)).await?;
        let d: Deposit = read_row(&found.ok_or(NOT_FOUND)?.0)?;
        if d.owner()? != party {
            return Err(NOT_FOUND);
        }
        if d.connected && request.choice != SavingsMaturityChoice::PayOut {
            return Err(SavingsError::TermsNotAvailable.into());
        }
        let today = self.outside.today().to_string();
        let params = (id, choice_word(request.choice), today.as_str());
        match tx
            .optional::<ChooseMaturity>(params)
            .await?
            .ok_or(Fault::Damaged)?
            .0
            .as_str()
        {
            "DONE" => {}
            "LATE" => return Err(SavingsError::MaturityTooLate.into()),
            _ => return Err(SavingsError::DepositState.into()),
        }
        let found = tx.optional::<crate::queries::DepositInTx>((id,)).await?;
        let now: Deposit = read_row(&found.ok_or(Fault::Damaged)?.0)?;
        Ok(SetMaturityChoiceResponse {
            deposit: self.shown_deposit(&now)?,
        })
    }

    pub(crate) async fn get_deposit_flow(
        &self,
        ctx: &mut Context,
        reader: Option<PartyId>,
        deposit: SavingsId,
        closing: Option<Money>,
    ) -> Result<GetDepositResponse, Fault> {
        let d = self.deposit(ctx, rid!(deposit)).await?;
        if let Some(party) = reader
            && d.owner()? != party
        {
            return Err(NOT_FOUND);
        }
        let closing = match closing {
            Some(named) if d.state == "open" => {
                let amount = Self::part_of(&d, Some(named))?;
                Some(self.closing(&d, amount)?.0)
            }
            Some(_) => return Err(SavingsError::DepositState.into()),
            None => None,
        };
        Ok(GetDepositResponse {
            deposit: self.shown_deposit(&d)?,
            closing,
        })
    }

    pub(crate) async fn list_deposits_flow(
        &self,
        ctx: &mut Context,
        party: PartyId,
        request: ListDepositsRequest,
    ) -> Result<ListDepositsResponse, Fault> {
        let token = request.page_token.as_ref();
        let after = token.map(|t| SavingsId::parse(t.as_str()).map_err(|_| NOT_FOUND));
        let after = after.transpose()?.map(|id| rid!(id));
        let size = request.page_size.unwrap_or(50).clamp(1, 100);
        let rows = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let params = (rid!(party), after, i64::from(size));
                    Ok::<_, Fault>(rx.all::<DepositsOf>(params).await?)
                })
            })
            .await?;
        let deposits = rows
            .iter()
            .map(|(text,)| self.shown_deposit(&read_row(text)?))
            .collect::<Result<Vec<_>, _>>()?;
        let full = u32::try_from(deposits.len()).is_ok_and(|n| n == size);
        let next = deposits.last().filter(|_| full);
        let next = next.map(|d| kit_contract::Token::parse(&d.id.to_string()));
        Ok(ListDepositsResponse {
            deposits,
            next_page_token: next.transpose().map_err(|_| Fault::Damaged)?,
        })
    }

    /// A check of a certificate shows status, amount and dates only (`SAV-033`).
    pub(crate) async fn verify_flow(
        &self,
        ctx: &mut Context,
        code: String,
    ) -> Result<VerifyCertificateResponse, Fault> {
        let found = ctx
            .read_boxed(|rx| {
                let code = &code;
                Box::pin(async move {
                    Ok::<_, Fault>(rx.optional::<DepositByCode>((code.as_str(),)).await?)
                })
            })
            .await?;
        let d: Deposit = read_row(&found.ok_or(NOT_FOUND)?.0)?;
        Ok(VerifyCertificateResponse {
            state: state_of(&d.state)?,
            amount: d.money(d.amount)?,
            opened_on: business(&d.opened_on)?,
            matures_on: calendar(date(&d.matures_on)?)?,
        })
    }
}
