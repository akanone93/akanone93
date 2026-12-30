// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The guarantor (LND-104, W-0025): `GetGuarantee` and `InviteGuarantor`. A guarantor sees one
//! fixed version of the offer and nothing else of the borrower.

use kit_contract::{Admitted, Caller, Code, Principal};
use kit_db::{Cause, Context, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{ApplicationId, Instant, PartyId};
use serde::Deserialize;

use crate::access::Borrower;
use crate::application::{changed, owns};
use crate::fault::Fault;
use crate::guarantee_view::{CONTRACT, GUARANTEE, Shown, Standing, answer, token};
use crate::offer::Offer;
use crate::once::Once;
use crate::product::GuarantorNeed;
use crate::queries::{
    InsertGuarantee, InsertView, LapseInvited, LiveGuarantee, OpenCode, ReadApplication,
    ReadGuarantee, ReadOffer, ReadView, ViewGuarantee,
};
use crate::repayment::masked;
use crate::row::Row;
use crate::{
    GetGuaranteeRequest, GetGuaranteeResponse, InviteGuarantorRequest, InviteGuarantorResponse,
    LendingError, LendingModule, op,
};

const MILLION: i128 = 1_000_000;

/// A guarantee as it is stored, with what the database says of it now.
#[derive(Deserialize)]
pub(crate) struct Held {
    pub(crate) application_id: String,
    pub(crate) offer_version: u32,
    pub(crate) borrower: String,
    pub(crate) guarantor: Option<String>,
    pub(crate) state: String,
    opened: Vec<String>,
    required: Vec<String>,
    /// The waiting time has passed and the required documents were opened.
    pub(crate) ready: bool,
    accept_from: Option<String>,
    content: String,
    pub(crate) view_hash: String,
}

pub(crate) async fn held(tx: &mut Tx<'_>, id: &str) -> Result<Held, Fault> {
    let found = tx.optional::<ReadGuarantee>((id,)).await?;
    let (text,) = found.ok_or_else(Fault::not_found)?;
    serde_json::from_str(&text).map_err(|_| Fault::Damaged)
}

/// A guarantor asks only for itself.
pub(crate) fn guarantor(principal: &Principal) -> Result<PartyId, Fault> {
    let who = Borrower::of(principal)?;
    if principal.caller() != Caller::Customer || who.acting_for.is_some() {
        return Err(GeneralError::NotAllowed.into_fault());
    }
    Ok(who.person)
}

trait IntoFault {
    fn into_fault(self) -> Fault;
}

impl IntoFault for GeneralError {
    fn into_fault(self) -> Fault {
        Fault::General(self)
    }
}

/// The own application with the offer that can still be accepted.
async fn offered(tx: &mut Tx<'_>, who: Borrower, id: &str) -> Result<(Row, Offer), Fault> {
    let found = tx.optional::<ReadApplication>((id,)).await?;
    let (text, lapsed) = found.ok_or_else(Fault::not_found)?;
    let row = Row::read(&text, lapsed)?;
    if !owns(who, &row) {
        return Err(Fault::not_found());
    }
    let found = tx.optional::<ReadOffer>((id,)).await?;
    let offer = found
        .map(|(text, lapsed)| Offer::read(&text, lapsed))
        .transpose()?;
    match offer {
        Some(offer) if row.state == "offered" && !offer.void && !offer.lapsed => Ok((row, offer)),
        Some(offer) if offer.lapsed => Err(LendingError::OfferExpired.into()),
        _ => Err(changed()),
    }
}

/// The view of an offer for the borrower, with the live guarantee where there is one.
async fn previewed(
    tx: &mut Tx<'_>,
    application: &str,
    version: u32,
    open: Option<&str>,
) -> Result<Option<GetGuaranteeResponse>, Fault> {
    let version = i32::try_from(version).map_err(|_| Fault::Damaged)?;
    let found = tx.optional::<ReadView>((application, version)).await?;
    let Some((content, view_hash, required)) = found else {
        return Ok(None);
    };
    let shown: Shown = serde_json::from_str(&content).map_err(|_| Fault::Damaged)?;
    let live = tx.optional::<LiveGuarantee>((application,)).await?;
    let (id, state) = live.map_or((None, "preview".to_owned()), |l| (Some(l.0), l.1));
    let standing = Standing {
        id,
        state,
        view_hash,
        required: serde_json::from_str(&required).map_err(|_| Fault::Damaged)?,
        opened: Vec::new(),
        accept_from: None,
    };
    answer(&shown, &standing, open).map(Some)
}

/// The view of a guarantee for its guarantor; the look and an opened document are noted.
async fn seen(
    tx: &mut Tx<'_>,
    id: &str,
    person: PartyId,
    open: Option<&str>,
) -> Result<GetGuaranteeResponse, Fault> {
    if held(tx, id).await?.guarantor.as_deref() != Some(&*person.to_string()) {
        return Err(Fault::not_found());
    }
    tx.run::<ViewGuarantee>((id, open.unwrap_or_default()))
        .await?;
    let held = held(tx, id).await?;
    let shown: Shown = serde_json::from_str(&held.content).map_err(|_| Fault::Damaged)?;
    let standing = Standing {
        id: Some(id.to_owned()),
        state: held.state,
        view_hash: held.view_hash,
        required: held.required,
        opened: held.opened,
        accept_from: held.accept_from,
    };
    answer(&shown, &standing, open)
}

/// What the request names.
enum Named {
    Code(String),
    Application(ApplicationId),
    Guarantee(String),
}

fn named(module: &LendingModule, request: &GetGuaranteeRequest) -> Result<Named, Fault> {
    let code = request.code.as_ref();
    let code = code.map(|c| Named::Code(module.outside.codes.keeps(c.as_str())));
    let application = request.application_id.map(Named::Application);
    let guarantee = request.guarantee_id.as_ref();
    let guarantee = guarantee.map(|g| Named::Guarantee(g.to_string()));
    let mut all = [code, application, guarantee].into_iter().flatten();
    match (all.next(), all.next()) {
        (Some(one), None) => Ok(one),
        _ => Err(Fault::invalid("code")),
    }
}

/// A new ID, random and of the form of a UUID.
fn new_id(module: &LendingModule) -> String {
    let mut bytes = [0_u8; 16];
    module.outside.random.fill(&mut bytes);
    let mut number = u128::from_be_bytes(bytes);
    // Version 4 and its variant.
    number &= !((0xf_u128 << 76) | (0x3_u128 << 62));
    number |= (0x4_u128 << 76) | (0x2_u128 << 62);
    let hex = format!("{number:032x}");
    let mut text = String::new();
    for (at, letter) in hex.chars().enumerate() {
        if matches!(at, 8 | 12 | 16 | 20) {
            text.push('-');
        }
        text.push(letter);
    }
    text
}

impl LendingModule {
    /// Whether the person can be a guarantor: active, identified and of age.
    pub(crate) async fn eligible(&self, person: PartyId) -> Result<bool, Fault> {
        let youngest = self.terms().await?.majority_age;
        let facts = self.facts(person).await?;
        Ok(facts.active && facts.level >= 1 && facts.age.is_some_and(|a| a >= youngest))
    }

    /// The guarantee of a code for this person. Every refusal is the same, and its try stays
    /// counted, as it is committed before the answer.
    pub(crate) async fn open_code(
        &self,
        ctx: &mut Context,
        principal: &Principal,
        kept: &str,
        eligible: bool,
    ) -> Result<String, Fault> {
        let person = guarantor(principal)?.to_string();
        let device = principal.device().map(|d| d.id.to_string());
        let (device, kept) = (device.unwrap_or_default(), kept.to_owned());
        self.boundaries.step_boundary(Boundary::new(
            "lending.Guarantee",
            "code",
            Moment::BeforeChange,
        ));
        let found = ctx
            .transaction_boxed(Cause::operation("lending.OpenCode"), |tx| {
                let (person, device, kept) = (person.clone(), device.clone(), kept.clone());
                Box::pin(async move {
                    let params = (&*person, &*device, &*kept, eligible);
                    Ok::<_, Fault>(tx.optional::<OpenCode>(params).await?)
                })
            })
            .await?;
        let found = found.and_then(|(id,)| id);
        found.ok_or_else(|| LendingError::GuarantorNotEligible.into())
    }

    pub(crate) async fn guarantee_view(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetGuarantee>,
        request: &GetGuaranteeRequest,
    ) -> Result<GetGuaranteeResponse, Fault> {
        let principal = admitted.principal();
        let person = guarantor(principal)?;
        let open = request.open_document.as_ref().map(Code::as_str);
        if open.is_some_and(|d| d != CONTRACT && d != GUARANTEE) {
            return Err(Fault::invalid("openDocument"));
        }
        let named = named(self, request)?;
        // The code itself is nowhere kept, also not in what identifies a repeat.
        let mut hidden = request.clone();
        if let Named::Code(kept) = &named {
            hidden.code = Some(token(kept)?);
        }
        self.once(ctx, admitted, &hidden, async |ctx, once| {
            let id = match &named {
                Named::Application(id) => {
                    return self.preview(ctx, principal, *id, open, once).await;
                }
                Named::Code(kept) => {
                    let eligible = self.eligible(person).await?;
                    self.open_code(ctx, principal, kept, eligible).await?
                }
                Named::Guarantee(id) => id.clone(),
            };
            self.boundaries.step_boundary(Boundary::new(
                "lending.Guarantee",
                "seen",
                Moment::BeforeChange,
            ));
            let open = open.map(str::to_owned);
            ctx.transaction_boxed(Cause::operation("lending.GetGuarantee"), |tx| {
                let (id, open, once) = (id.clone(), open.clone(), once.clone());
                Box::pin(async move {
                    if let Some(first) = once.first(tx).await? {
                        return Ok::<_, Fault>(first);
                    }
                    let answer = seen(tx, &id, person, open.as_deref()).await?;
                    once.keep(tx, &answer).await?;
                    Ok(answer)
                })
            })
            .await
        })
        .await
    }

    /// The borrower sees what the guarantor will see, before a code is made (W-0025).
    async fn preview(
        &self,
        ctx: &mut Context,
        principal: &Principal,
        id: ApplicationId,
        open: Option<&str>,
        once: &Once,
    ) -> Result<GetGuaranteeResponse, Fault> {
        let who = Borrower::of(principal)?;
        let id = id.to_string();
        self.boundaries.step_boundary(Boundary::new(
            "lending.Guarantee",
            "offer",
            Moment::BeforeChange,
        ));
        let (row, offer, made) = ctx
            .transaction_boxed(Cause::operation("lending.GetGuarantee"), |tx| {
                let id = id.clone();
                Box::pin(async move {
                    let (row, offer) = offered(tx, who, &id).await?;
                    let version = i32::try_from(offer.version).map_err(|_| Fault::Damaged)?;
                    let made = tx.optional::<ReadView>((&id, version)).await?.is_some();
                    Ok::<_, Fault>((row, offer, made))
                })
            })
            .await?;
        let view = if made {
            None
        } else {
            Some(self.fix_view(who, &row, &offer).await?)
        };
        self.boundaries.step_boundary(Boundary::new(
            "lending.Guarantee",
            "view",
            Moment::BeforeStoring,
        ));
        let open = open.map(str::to_owned);
        ctx.transaction_boxed(Cause::operation("lending.GetGuarantee"), |tx| {
            let (id, open, once) = (id.clone(), open.clone(), once.clone());
            let (view, version) = (view.clone(), offer.version);
            Box::pin(async move {
                if let Some(first) = once.first(tx).await? {
                    return Ok::<_, Fault>(first);
                }
                if let Some(view) = view {
                    tx.run::<InsertView>((&view,)).await?;
                }
                let answer = previewed(tx, &id, version, open.as_deref()).await?;
                let answer = answer.ok_or(Fault::Damaged)?;
                once.keep(tx, &answer).await?;
                Ok(answer)
            })
        })
        .await
    }

    /// The row of the view of an offer: what is shown, the liability and the settings that
    /// count for it.
    async fn fix_view(&self, who: Borrower, row: &Row, offer: &Offer) -> Result<String, Fault> {
        let terms = self.terms().await?;
        let product = terms.version(&row.product_code, row.product_version);
        let product = product.ok_or(LendingError::ProductNotAvailable)?;
        if product.guarantor == GuarantorNeed::None {
            return Err(LendingError::GuarantorNotEligible.into());
        }
        self.boundaries.step_boundary(Boundary::new(
            "lending.Guarantee",
            "name",
            Moment::BeforeSending,
        ));
        let name = self.outside.parties.name(who.id()).await;
        let total = offer.schedule.iter().try_fold(0_i64, |sum, line| {
            sum.checked_add(line.principal)?
                .checked_add(line.interest)?
                .checked_add(line.fees)
        });
        let total = total.ok_or(Fault::Damaged)?;
        let share = i128::from(terms.guarantee_share.parts().clamp(10_000, 1_000_000));
        let most = i128::from(total).saturating_mul(share) / MILLION;
        let most = i64::try_from(most).map_err(|_| Fault::Damaged)?;
        let mut shown = Shown {
            borrower_name: masked(&name.ok_or_else(Fault::down)?),
            currency: offer.currency.clone(),
            amount: offer.amount,
            instalments: offer.schedule.clone(),
            total_to_pay: total,
            yearly_cost: offer.yearly_cost,
            most_owed: most,
            asked_when_code: "borrower_does_not_pay".to_owned(),
            withdraw_code: "until_payout_is_sent".to_owned(),
            valid_until: offer.valid_until.clone(),
            contract_ref: offer.contract_ref.clone(),
            guarantee_ref: String::new(),
        };
        let figures = serde_json::to_string(&shown).map_err(|_| Fault::Damaged)?;
        self.boundaries.step_boundary(Boundary::new(
            "lending.Guarantee",
            "document",
            Moment::BeforeSending,
        ));
        let documents = &self.outside.documents;
        let written = documents.guarantee(who.id(), &figures).await;
        shown.guarantee_ref = written.ok_or_else(Fault::down)?;
        let mut required = vec![GUARANTEE];
        if terms.guarantor_reads_contract {
            required.push(CONTRACT);
        }
        let view = serde_json::json!({
            "application_id": row.id,
            "offer_version": offer.version,
            "content": serde_json::to_string(&shown).map_err(|_| Fault::Damaged)?,
            "total_to_pay": total,
            "liability": most,
            "wait_seconds": terms.guarantor_wait_seconds.min(7 * 86_400),
            "documents_required": required,
            "guarantee_ref": shown.guarantee_ref,
        });
        Ok(view.to_string())
    }

    /// Makes the code. Making it is the consent of the borrower to what was shown.
    pub(crate) async fn invite(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::InviteGuarantor>,
        request: &InviteGuarantorRequest,
    ) -> Result<InviteGuarantorResponse, Fault> {
        let who = Borrower::of(admitted.principal())?;
        guarantor(admitted.principal())?;
        let once = Once::of(admitted, request)?;
        // What is kept names the invitation; the code is made from it again.
        let coded = |mut kept: InviteGuarantorResponse| {
            kept.code = token(&self.outside.codes.code_of(kept.code.as_str()))?;
            Ok::<_, Fault>(kept)
        };
        if let Some(first) = once.first::<InviteGuarantorResponse>(tx).await? {
            return coded(first);
        }
        let application = request.application_id.to_string();
        let (_, offer) = offered(tx, who, &application).await?;
        let version = i32::try_from(offer.version).map_err(|_| Fault::Damaged)?;
        let view = tx.optional::<ReadView>((&application, version)).await?;
        if view.is_none() {
            return Err(LendingError::OfferNotOpened.into());
        }
        let live = tx.optional::<LiveGuarantee>((&application,)).await?;
        if live.is_some_and(|l| l.1 == "accepted") {
            return Err(changed());
        }
        tx.run::<LapseInvited>((&application,)).await?;
        let id = new_id(self);
        let kept = self.outside.codes.keeps(&self.outside.codes.code_of(&id));
        tx.run::<InsertGuarantee>((&id, &application, version, &kept))
            .await?;
        let answer = InviteGuarantorResponse {
            code: token(&id)?,
            expires_at: Instant::parse(&offer.valid_until).map_err(|_| Fault::Damaged)?,
        };
        once.keep(tx, &answer).await?;
        coded(answer)
    }
}
