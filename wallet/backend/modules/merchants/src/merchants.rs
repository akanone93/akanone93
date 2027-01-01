// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The merchant: application, contract, name, category, status and end (MER-001 to MER-006,
//! MER-020, MER-021, MER-085, MER-087).

use kit_contract::{Admitted, Approval, Wire};
use kit_db::Context;
use kit_errors::GeneralError;
use kit_ids::{PartyId, WalletId};
use serde_json::{Value, json};

use crate::core::{Work, read_id, text};
use crate::fault::{DAMAGED, Fault, NOT_FOUND};
use crate::once::Once;
use crate::ports::Funds;
use crate::{
    AcceptContractRequest, AcceptContractResponse, ApplyRequest, ApplyResponse,
    ApproveContractRequest, ApproveContractResponse, ApproveNameRequest, ApproveNameResponse,
    ChangeCategoryRequest, ChangeCategoryResponse, ChangeNameRequest, ChangeNameResponse,
    CloseRequest, CloseResponse, DecideApplicationRequest, DecideApplicationResponse,
    MerchantError, MerchantKind, MerchantModule, Outside, SetStatusRequest, SetStatusResponse,
    UpgradeRequest, UpgradeResponse, Values, names, op,
};

/// The class of a category: only what is listed can be sold (MER-004).
fn class(values: &Values, category: &str) -> Result<&'static str, Fault> {
    let found = values.categories.iter().find(|c| c.code == category);
    match found {
        Some(category) if category.restricted => Ok("restricted"),
        Some(_) => Ok("allowed"),
        None => Err(MerchantError::CategoryForbidden.into()),
    }
}

fn name(values: &Values, name: &str) -> Result<Value, Fault> {
    if !names::proper(name) {
        return Err(GeneralError::InvalidRequest {
            field: "publicName",
        }
        .into());
    }
    Ok(names::given(name, &values.reserved_names))
}

/// The wire form of a text of a person, only to compare and to store it.
fn field(request: &Value, name: &str) -> Result<String, Fault> {
    Ok(text(request, name)?.to_owned())
}

impl<O: Outside> MerchantModule<O> {
    pub(crate) async fn apply_for(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Apply>,
        request: ApplyRequest,
    ) -> Result<ApplyResponse, Fault> {
        let once = Once::of(admitted, &request)?;
        if let Some(first) = once.known(ctx).await? {
            return Ok(first);
        }
        let values = self.values().await?;
        let wire = request.write();
        let class = class(&values, request.category.as_str())?;
        let name = name(&values, &field(&wire, "publicName")?)?;
        let mut who = self.who(ctx, admitted, &json!({})).await?;
        let person = who.person.ok_or(GeneralError::NotAllowed)?;
        let small = request.kind == MerchantKind::Micro;
        // A person sells in the own name; everybody else has applied at `onboarding` (MER-001).
        let party = match (small, request.application_id) {
            (true, None) if class == "allowed" => person,
            (true, None) => return Err(MerchantError::CategoryForbidden.into()),
            (false, Some(application)) => {
                let found = self.outside.application(application).await?;
                let found = found.filter(|a| a.for_merchant).ok_or(NOT_FOUND)?;
                self.speaks_for(person, found.party).await?;
                found.party
            }
            _ => {
                return Err(GeneralError::InvalidRequest {
                    field: "applicationId",
                }
                .into());
            }
        };
        if !self.outside.known(party).await? {
            return Err(GeneralError::AssuranceTooLow.into());
        }
        let review = self.outside.wants_review(party).await?;
        if let Some(who) = who.json.as_object_mut() {
            who.insert("party".to_owned(), json!(party.to_string()));
        }
        let timing = if values.settles_at_once {
            "immediate"
        } else {
            "standard"
        };
        let given = json!({"name": name, "class": class, "timing": timing, "review": review});
        let answer: ApplyResponse = self
            .commit::<op::Apply, _>(ctx, &once, "apply", (&who.json, &wire, given))
            .await?;
        // The worker does the same where this does not come through (MER-005).
        let _later = self.open_shop(ctx, &answer.merchant.id.to_string()).await;
        Ok(answer)
    }

    /// Whoever is not the party itself has to hold its right `shop.owner`.
    async fn speaks_for(&self, person: PartyId, party: PartyId) -> Result<(), Fault> {
        let itself = person == party;
        let place = party.to_string();
        if itself || self.outside.has_right(person, &place, "shop.owner").await? {
            return Ok(());
        }
        Err(NOT_FOUND)
    }

    /// Opens the wallet of an approved merchant, who can sell from then on (MER-005). Doing it
    /// again changes nothing.
    pub(crate) async fn open_shop(&self, ctx: &mut Context, merchant: &str) -> Result<(), Fault> {
        let facts = self.facts(ctx, merchant).await?;
        if text(&facts, "state")? != "approved" {
            return Ok(());
        }
        let party = read_id(text(&facts, "partyId")?)?;
        let currency = text(&facts, "currency")?;
        let evidence = facts.get("opening").and_then(Value::as_array);
        let evidence: Vec<String> = evidence
            .and_then(|all| all.iter().map(|one| one.as_str().map(Into::into)).collect())
            .ok_or(DAMAGED)?;
        self.sending("merchants.OpenWallet");
        let merchant_id = read_id(merchant)?;
        let wallet = self
            .outside
            .open_wallet(party, merchant_id, currency, &evidence);
        let wallet = wallet.await?;
        let work = Work {
            name: "activate",
            who: &self.itself(),
            request: &json!({"merchantId": merchant}),
            given: &json!({"wallet": wallet.to_string()}),
        };
        self.note(ctx, "merchants.Activate", work).await?;
        Ok(())
    }

    pub(crate) async fn ask_upgrade(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Upgrade>,
        request: UpgradeRequest,
    ) -> Result<UpgradeResponse, Fault> {
        let facts = self.facts(ctx, &request.merchant_id.to_string()).await?;
        let found = self.outside.application(request.application_id).await?;
        let party: PartyId = read_id(text(&facts, "partyId")?)?;
        // The application of somebody else does not exist.
        if !found.is_some_and(|a| a.for_merchant && a.party == party) {
            return Err(NOT_FOUND);
        }
        self.change(ctx, admitted, &request, "upgrade", Value::Null)
            .await
    }

    pub(crate) async fn take_contract(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::AcceptContract>,
        request: AcceptContractRequest,
    ) -> Result<AcceptContractResponse, Fault> {
        let given = json!({"contract": self.values().await?.contract_version});
        self.change(ctx, admitted, &request, "accept_contract", given)
            .await
    }

    pub(crate) async fn decide_on(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::DecideApplication>,
        request: DecideApplicationRequest,
    ) -> Result<DecideApplicationResponse, Fault> {
        let values = self.values().await?;
        let papers = values
            .categories
            .iter()
            .map(|c| (c.code.clone(), json!(c.papers)));
        let papers: serde_json::Map<String, Value> = papers.collect();
        let given = json!({"papers": papers});
        let answer = self
            .change(ctx, admitted, &request, "decide_application", given)
            .await?;
        let _later = self.open_shop(ctx, &request.merchant_id.to_string()).await;
        Ok(answer)
    }

    pub(crate) async fn sign_contract(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ApproveContract>,
        request: ApproveContractRequest,
    ) -> Result<ApproveContractResponse, Fault> {
        let answer = self
            .change(ctx, admitted, &request, "approve_contract", Value::Null)
            .await?;
        let _later = self.open_shop(ctx, &request.merchant_id.to_string()).await;
        Ok(answer)
    }

    pub(crate) async fn decide_name(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ApproveName>,
        request: ApproveNameRequest,
    ) -> Result<ApproveNameResponse, Fault> {
        self.change(ctx, admitted, &request, "approve_name", Value::Null)
            .await
    }

    pub(crate) async fn propose_name(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ChangeName>,
        request: ChangeNameRequest,
    ) -> Result<ChangeNameResponse, Fault> {
        let wished = field(&request.write(), "publicName")?;
        let given = json!({"name": name(&self.values().await?, &wished)?});
        self.change(ctx, admitted, &request, "change_name", given)
            .await
    }

    pub(crate) async fn propose_category(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ChangeCategory>,
        request: ChangeCategoryRequest,
    ) -> Result<ChangeCategoryResponse, Fault> {
        let class = class(&self.values().await?, request.category.as_str())?;
        let given = json!({"class": class});
        self.change(ctx, admitted, &request, "change_category", given)
            .await
    }

    /// Down with one person, up from a suspension with two and a reason (MER-086).
    pub(crate) async fn put_status(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::SetStatus>,
        request: SetStatusRequest,
    ) -> Result<SetStatusResponse, Fault> {
        let done = self
            .change(ctx, admitted, &request, "set_status", Value::Null)
            .await;
        if matches!(done, Err(Fault::Pair)) {
            admitted.demand(&[Approval::FourEyes, Approval::Reason])?;
        }
        done
    }

    /// Ends the merchant when nothing is open here or at another module (MER-087).
    pub(crate) async fn end_merchant(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Close>,
        request: CloseRequest,
    ) -> Result<CloseResponse, Fault> {
        let once = Once::of(admitted, &request)?;
        if let Some(first) = once.known(ctx).await? {
            return Ok(first);
        }
        let wire = request.write();
        let who = self.who(ctx, admitted, &wire).await?;
        let seen = self.settled(ctx, &request.merchant_id.to_string()).await?;
        let given = json!({"seen": seen});
        self.commit::<op::Close, _>(ctx, &once, "close_merchant", (&who.json, &wire, given))
            .await
    }

    /// Whether everything is settled; what is not yet settled is paid out now. The answer names
    /// the last payment that was seen, so that one that comes in between is not overlooked.
    pub(crate) async fn settled(&self, ctx: &mut Context, merchant: &str) -> Result<Value, Fault> {
        let facts = self.facts(ctx, merchant).await?;
        let items = facts
            .get("items")
            .and_then(Value::as_array)
            .ok_or(DAMAGED)?;
        let open = |item: &Value| {
            item.get("kind").and_then(Value::as_str) != Some("MERCHANT_OPEN_ITEM_KIND_LINK")
        };
        if items.iter().any(open) {
            return Err(MerchantError::ObligationsOpen.into());
        }
        let mut funds = self.funds(merchant, &facts).await?;
        if funds.unsettled > 0 {
            let seen = crate::core::number(&facts, "seen")?;
            self.sending("merchants.PayOut");
            let reference = format!("close/{merchant}/{seen}");
            self.outside.pay_out(&reference, read_id(merchant)?).await?;
            funds = self.funds(merchant, &facts).await?;
        }
        if funds != Funds::default() {
            return Err(MerchantError::ObligationsOpen.into());
        }
        facts.get("seen").cloned().ok_or(DAMAGED)
    }

    pub(crate) async fn funds(&self, merchant: &str, facts: &Value) -> Result<Funds, Fault> {
        let wallet = facts.get("walletId").and_then(Value::as_str);
        let wallet: Option<WalletId> = wallet.map(read_id).transpose()?;
        Ok(self.outside.funds(read_id(merchant)?, wallet).await?)
    }
}
