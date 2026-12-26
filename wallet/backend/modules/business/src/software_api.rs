// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The interface of company software (BUS-100, BUS-101): a signed call, and a payment that
//! waits for persons. No payment of software goes without them: `BUS-102` is not built.

use kit_contract::{Admitted, Halt, Hash};
use kit_db::{Cause, Context, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{Instant, PartyId};
use serde_json::json;

use crate::access::{Acting, Member, Touches, member_in};
use crate::file_head::head;
use crate::module::{accept, acting};
use crate::once::Once;
use crate::orders::{NewOrder, order_state, parsed};
use crate::queries::{FileShown, SoftwareOrder, SupplierOf, TakeCall};
use crate::{
    ApiCreatePaymentRequest, ApiCreatePaymentResponse, ApiGetStatusRequest, ApiGetStatusResponse,
    BusinessError, BusinessModule, BusinessOrderKind, Facts, Fault, op,
};

const FLOW: &str = "business.ApiCreatePayment";

/// A call of company software as the request layer received it.
pub struct SoftwareCall {
    /// The public P-256 key, as base64 of its DER form.
    pub public_key: String,
    /// The network address that the call came from, as the request layer saw it.
    pub address: String,
    /// When the software signed.
    pub signed_at: Instant,
    /// The key of this request.
    pub key: String,
    /// The hash of the body.
    pub body: Hash,
    /// The signature over [`SoftwareCall::signed_text`].
    pub signature: Vec<u8>,
}

impl SoftwareCall {
    /// What the software signs.
    #[must_use]
    pub fn signed_text(&self) -> String {
        format!(
            "{}\n{}\n{}\n{}",
            self.signed_at,
            self.key,
            self.address,
            self.body.as_str()
        )
    }
}

fn refused() -> Fault {
    BusinessError::ApiRequestRefused.into()
}

impl BusinessModule {
    /// The principal of a signed call (`BUS-100`): a living key of the company, an allowed
    /// address, in time, and never taken before.
    ///
    /// # Errors
    /// `WLT-2180` for every call that does not hold, without saying why.
    pub async fn software_call(
        &self,
        ctx: &mut Context,
        call: &SoftwareCall,
    ) -> Result<PartyId, Fault> {
        let base64 = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'=');
        let key = &call.public_key;
        if !(100..=200).contains(&key.len())
            || !key.len().is_multiple_of(4)
            || !key.bytes().all(base64)
        {
            return Err(refused());
        }
        let step = |moment| Boundary::new("business.softwareCall", "take", moment);
        self.boundaries.step_boundary(step(Moment::BeforeSending));
        let text = call.signed_text();
        if self.others.verifies(key, &text, &call.signature).await != Ok(true) {
            return Err(refused());
        }
        let at = call.signed_at.to_string();
        let skew = i32::try_from(self.settings.signature_skew.as_secs())
            .map_err(|_| Fault::Damaged("skew"))?;
        self.boundaries.step_boundary(step(Moment::BeforeChange));
        let row = ctx
            .transaction_boxed(Cause::operation("business.softwareCall"), |tx| {
                let at = &at;
                Box::pin(async move {
                    let params = (&**key, &*call.address, &**at, &*call.key, skew);
                    Ok::<_, Fault>(tx.optional::<TakeCall>(params).await?)
                })
            })
            .await?;
        let principal = row.and_then(|row| row.0).ok_or_else(refused)?;
        PartyId::parse(&principal).map_err(|_| Fault::Damaged("party"))
    }

    pub(crate) async fn do_api_create_payment(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ApiCreatePayment>,
        request: ApiCreatePaymentRequest,
    ) -> Result<ApiCreatePaymentResponse, Halt<BusinessError>> {
        let record = request.source_wallet.to_string();
        self.software_payment(ctx, admitted, request)
            .await
            .map_err(|fault| crate::fault::halt(fault, &record))
    }

    /// The rights of the software for this account and amount, at this moment.
    async fn software_may(
        &self,
        tx: &mut Tx<'_>,
        who: Acting,
        request: &ApiCreatePaymentRequest,
    ) -> Result<Member, Fault> {
        let member = member_in(tx, who, true).await?;
        let wallet = request.source_wallet.to_string();
        let touches = Touches {
            wallet: Some(&wallet),
            amount: Some(request.amount),
        };
        let may = member.technical
            && member.wallets.contains(&wallet)
            && member.may(&["company.payments.create"], true, touches);
        if !may {
            return Err(BusinessError::TechnicalUserLimit.into());
        }
        Ok(member)
    }

    async fn software_payment(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ApiCreatePayment>,
        request: ApiCreatePaymentRequest,
    ) -> Result<ApiCreatePaymentResponse, Fault> {
        let who = acting(admitted)?;
        let once = Once::of(admitted, &request)?;
        if request.amount.minor_units() <= 0 {
            return Err(Fault::invalid("amount"));
        }
        self.boundaries
            .step_boundary(Boundary::new(FLOW, "check_request", Moment::BeforeChange));
        let first: Option<ApiCreatePaymentResponse> = ctx
            .transaction_boxed(Cause::operation(FLOW), |tx| {
                let (once, request) = (&once, &request);
                Box::pin(async move {
                    // Rights first: a revoked key learns nothing, not even an old answer.
                    self.software_may(tx, who, request).await?;
                    once.first(tx).await
                })
            })
            .await?;
        if let Some(answer) = first {
            return Ok(answer);
        }
        let target = request.target_id.to_string();
        let key = admitted.key().ok_or(Fault::invalid("idempotency_key"))?;
        let step = Boundary::new(FLOW, "submit_payment", Moment::BeforeSending);
        self.boundaries.step_boundary(step);
        let content = self
            .others
            .submit(
                who.organisation,
                who.person,
                request.source_wallet,
                &target,
                request.amount,
                key.as_str(),
            )
            .await?;
        let facts = self.others.facts(&content).await?;
        // The engine holds what was asked for, or no order is made of it.
        let same = facts.organisation == who.organisation
            && facts.creator == who.person
            && facts.wallet == request.source_wallet
            && facts.amount == request.amount
            && facts.target == target;
        if !same || !content.starts_with("mov_") {
            return Err(Fault::Damaged("movement"));
        }
        self.boundaries
            .step_boundary(Boundary::new(FLOW, "submit_payment", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(FLOW), |tx| {
            let (once, request, facts, content) = (&once, &request, &facts, &content);
            Box::pin(async move {
                self.software_order(tx, who, once, request, facts, content)
                    .await
            })
        })
        .await
    }

    async fn software_order(
        &self,
        tx: &mut Tx<'_>,
        who: Acting,
        once: &Once,
        request: &ApiCreatePaymentRequest,
        facts: &Facts,
        content: &str,
    ) -> Result<ApiCreatePaymentResponse, Fault> {
        let member = self.software_may(tx, who, request).await?;
        if let Some(answer) = once.first(tx).await? {
            return Ok(answer);
        }
        let supplier = request.supplier_id.as_ref().map(ToString::to_string);
        let params = (&*member.account, supplier.as_deref(), &*facts.target);
        let row = tx.optional::<SupplierOf>(params).await?;
        let found = row.and_then(|row| row.0);
        if supplier.is_some() && found.is_none() {
            return Err(Fault::not_found());
        }
        let found: Option<crate::BusinessSupplier> = found
            .map(|text| accept(crate::orders::parsed(&text)?))
            .transpose()?;
        if let Some(waiting) = found
            .as_ref()
            .filter(|s| s.state != crate::BusinessSupplierState::Active)
        {
            let usable_from = waiting.usable_from;
            return Err(BusinessError::SupplierNotUsable { usable_from }.into());
        }
        let same = found
            .as_ref()
            .is_some_and(|s| s.external_ref.to_string() == facts.target);
        let supplier = found.as_ref().map(|s| s.supplier_id.to_string());
        let wallet = request.source_wallet.to_string();
        let order = NewOrder {
            account: &member.account,
            creator: who.person,
            kind: BusinessOrderKind::Payment,
            service: "payments",
            content_id: content,
            wallet: &wallet,
            amount: facts.amount,
            movement_type: Some(&facts.movement_type),
            new_supplier: !same && !member.wallets.contains(&facts.target),
            supplier: supplier.as_deref(),
            content_hash: &facts.content_hash,
            urgent: false,
            execute_on: None,
            deadline: facts.deadline,
        };
        let sent = self.create_order(tx, &order).await?;
        let answer = ApiCreatePaymentResponse {
            order_id: accept(json!(sent.id))?,
            state: order_state("waiting")?,
            movement_id: Some(accept(json!(content))?),
        };
        once.keep(tx, &answer).await?;
        Ok(answer)
    }

    async fn living_software(&self, ctx: &mut Context, who: Acting) -> Result<Member, Fault> {
        const CREATES: [&str; 3] = [
            "company.payments.create",
            "company.files.create",
            "company.salary.create",
        ];
        let member = self.require_or_software(ctx, who, &CREATES).await?;
        if !member.technical {
            return Err(BusinessError::TechnicalUserLimit.into());
        }
        Ok(member)
    }

    pub(crate) async fn do_api_get_status(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ApiGetStatus>,
        request: ApiGetStatusRequest,
    ) -> Result<ApiGetStatusResponse, Fault> {
        let who = acting(admitted)?;
        // A revoked key and the software of a closed company learn nothing.
        let member = self.living_software(ctx, who).await?;
        match (&request.order_id, &request.file_id) {
            (Some(order), None) => self.order_status(ctx, who, &order.to_string()).await,
            (None, Some(file)) => self.file_status(ctx, who, &member, &file.to_string()).await,
            _ => Err(Fault::not_found()),
        }
    }

    async fn order_status(
        &self,
        ctx: &mut Context,
        who: Acting,
        order: &str,
    ) -> Result<ApiGetStatusResponse, Fault> {
        let person = who.person.to_string();
        let rows = ctx
            .read_boxed(|rx| {
                let params = (order, &*person);
                Box::pin(async move { rx.all::<SoftwareOrder>(params).await })
            })
            .await?;
        let state = crate::module::one_row(rows).ok_or(Fault::not_found())?;
        Ok(ApiGetStatusResponse {
            order_state: Some(order_state(&state)?),
            file_state: None,
            sums: Vec::new(),
        })
    }

    /// The state of an own file. Of a salary file nothing but the state (BUS-101): a sum of
    /// one line is one salary.
    async fn file_status(
        &self,
        ctx: &mut Context,
        who: Acting,
        member: &Member,
        file: &str,
    ) -> Result<ApiGetStatusResponse, Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "business.Read",
            "file_status",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("business.Read"), |tx| {
            Box::pin(async move {
                let found = head(tx, file, Some(&member.account)).await?;
                if found.word("creator") != who.person.to_string() {
                    return Err(Fault::not_found());
                }
                let right = format!("company.{}.create", found.service());
                let touches = Touches {
                    wallet: Some(found.word("wallet")),
                    amount: None,
                };
                if !member.may(&[&right], false, touches) {
                    return Err(BusinessError::TechnicalUserLimit.into());
                }
                let state = found.word("state").to_ascii_uppercase();
                let sums = if found.service() == "salary" {
                    Vec::new()
                } else {
                    let row = tx.optional::<FileShown>((file,)).await?;
                    let all = parsed(&row.ok_or(Fault::Damaged("answer"))?.0)?;
                    let all = all.as_array().ok_or(Fault::Damaged("answer"))?.clone();
                    all.into_iter().map(accept).collect::<Result<_, _>>()?
                };
                Ok(ApiGetStatusResponse {
                    order_state: None,
                    file_state: Some(accept(json!(format!("BUSINESS_FILE_STATE_{state}")))?),
                    sums,
                })
            })
        })
        .await
    }
}
