// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Orders of every kind (BUS-010 to BUS-029): their creation for any part of the module, and
//! what is told when they change. Every change of an order is a function of the database.

use kit_contract::Wire;
use kit_db::Tx;
use kit_ids::{Instant, PartyId};
use kit_money::Money;
use serde_json::{Value, json};

use crate::module::{About, whom};
use crate::module::{accept, account_id, said, tell};
use crate::queries::{ChangeOrder, CreateOrder, Requirement};
use crate::{
    BusinessApprovalNeeded, BusinessError, BusinessEvent, BusinessModule, BusinessOrderDecided,
    BusinessOrderKind, BusinessOrderState, BusinessRequirement, Fault,
};

/// A content that needs approval, as its owner hands it in.
#[derive(Clone, Copy)]
pub(crate) struct NewOrder<'a> {
    pub(crate) account: &'a str,
    pub(crate) creator: PartyId,
    pub(crate) kind: BusinessOrderKind,
    /// `payments`, `files` or `salary`: the service whose approvers decide.
    pub(crate) service: &'static str,
    /// The movement, file or mandate.
    pub(crate) content_id: &'a str,
    pub(crate) wallet: &'a str,
    pub(crate) amount: Money,
    /// The type of the movement, where the content has one.
    pub(crate) movement_type: Option<&'a str>,
    pub(crate) new_supplier: bool,
    pub(crate) supplier: Option<&'a str>,
    /// Hash of the content that every approver confirms.
    pub(crate) content_hash: &'a str,
    pub(crate) urgent: bool,
    pub(crate) execute_on: Option<&'a str>,
    /// The end of the time of the owner of the content.
    pub(crate) deadline: Option<Instant>,
}

/// An order that waits for approval.
pub(crate) struct Sent {
    pub(crate) id: String,
    #[expect(dead_code, reason = "for software payments, which are not built")]
    pub(crate) requirement: BusinessRequirement,
}

/// Why the database did not do something with an order.
pub(crate) fn refused(outcome: &str) -> Fault {
    match outcome {
        "NOT_FOUND" => Fault::not_found(),
        "FORBIDDEN" => BusinessError::RightMissing.into(),
        "NOT_OPEN" => BusinessError::OrderNotOpen.into(),
        "NOT_USSD" => Fault::not_allowed(),
        "CONTENT_CHANGED" => BusinessError::ContentChanged.into(),
        "OWN" => BusinessError::OwnOrder.into(),
        "ORDER" => BusinessError::OrderOfApproval.into(),
        _ => Fault::Damaged("outcome"),
    }
}

/// What is missing for the requirement, by group (BUS-017).
fn approvers_missing(told: &Value) -> Fault {
    let short = |key: &str| {
        let number = |from: &str| {
            let value = told.get(from).and_then(|v| v.get(key));
            value.and_then(Value::as_u64).unwrap_or_default()
        };
        u32::try_from(number("requirement").saturating_sub(number("have"))).unwrap_or_default()
    };
    BusinessError::ApproversMissing {
        missing: short("total"),
        missing_group_a: short("groupA"),
        missing_group_b: short("groupB"),
    }
    .into()
}

pub(crate) fn parsed(text: &str) -> Result<Value, Fault> {
    serde_json::from_str(text).map_err(|_| Fault::Damaged("answer"))
}

pub(crate) fn order_state(word: &str) -> Result<BusinessOrderState, Fault> {
    let word = word.to_ascii_uppercase();
    accept(json!(format!("BUSINESS_ORDER_STATE_{word}")))
}

/// Tells what has become of an order: that it waits for persons, or how it was decided.
pub(crate) async fn tell_order(tx: &mut Tx<'_>, told: &Value) -> Result<(), Fault> {
    let account = said(told, "account");
    let order_id = accept(json!(said(told, "order")))?;
    let state = order_state(said(told, "state"))?;
    let event = match state {
        BusinessOrderState::Waiting => {
            let eligible = told.get("eligible").and_then(Value::as_array);
            let amount = told.get("amount").and_then(Value::as_i64);
            let total = amount.map(|units| {
                accept::<Money>(json!({ "currencyCode": said(told, "currency"),
                    "minorUnits": units.to_string() }))
            });
            BusinessEvent::ApprovalNeeded(BusinessApprovalNeeded {
                company_id: account_id(account)?,
                order_id,
                eligible_party_ids: eligible
                    .into_iter()
                    .flatten()
                    .cloned()
                    .map(accept)
                    .collect::<Result<_, _>>()?,
                total: total.transpose()?,
                number: 1,
                deadline: accept(json!(said(told, "expires_at")))?,
                urgent: told.get("urgent").and_then(Value::as_bool) == Some(true),
            })
        }
        BusinessOrderState::Approved
        | BusinessOrderState::Declined
        | BusinessOrderState::Expired
        | BusinessOrderState::Withdrawn => BusinessEvent::OrderDecided(BusinessOrderDecided {
            party_ids: whom(tx, account, About::Order(said(told, "order"))).await?,
            order_id,
            outcome: state,
        }),
        _ => return Ok(()),
    };
    tell(tx, account, event).await
}

impl BusinessModule {
    /// The approvers that the rules in force ask for (§4.2). Without a type, every rule with
    /// types counts.
    #[expect(
        clippy::too_many_arguments,
        reason = "the conditions of one rule (§2.4)"
    )]
    pub(crate) async fn requirement(
        &self,
        tx: &mut Tx<'_>,
        account: &str,
        movement_type: Option<&str>,
        wallet: &str,
        amount: Money,
        new_supplier: bool,
        file: bool,
    ) -> Result<BusinessRequirement, Fault> {
        let params = (
            account,
            movement_type,
            wallet,
            amount.minor_units(),
            amount.currency().code(),
            new_supplier,
            file,
        );
        let row = tx.optional::<Requirement>(params).await?;
        let text = row.and_then(|row| row.0).ok_or(Fault::Damaged("rules"))?;
        accept(parsed(&text)?)
    }

    /// Creates the order of a content and sends it for approval, or finds the one that stands.
    /// Too few eligible approvers refuse it (BUS-017); the caller takes the transaction back.
    pub(crate) async fn create_order(
        &self,
        tx: &mut Tx<'_>,
        new: &NewOrder<'_>,
    ) -> Result<Sent, Fault> {
        let lifetime = self.settings.approval_lifetime.as_secs();
        let order = json!({
            "id": self.new_uuid(), "account": new.account, "creator": new.creator.to_string(),
            "kind": new.kind.code(), "service": new.service, "content_id": new.content_id,
            "wallet": new.wallet, "amount": new.amount.minor_units().to_string(),
            "currency": new.amount.currency().code(), "type": new.movement_type,
            "new_supplier": new.new_supplier, "supplier": new.supplier,
            "hash": new.content_hash, "urgent": new.urgent, "execute_on": new.execute_on,
            "lifetime": lifetime.to_string(),
            "deadline": new.deadline.map(|at| at.write()),
        });
        let order = order.to_string();
        let row = tx.optional::<CreateOrder>((&order,)).await?;
        let told = parsed(&row.ok_or(Fault::Damaged("answer"))?.0)?;
        match said(&told, "outcome") {
            "OK" => tell_order(tx, &told).await?,
            // A returned order stays a draft until its content is sent again (BUS-021).
            "SAME" | "RETURNED" => {}
            "APPROVERS_MISSING" => return Err(approvers_missing(&told)),
            other => return Err(refused(other)),
        }
        let requirement = told.get("requirement").cloned();
        Ok(Sent {
            id: said(&told, "order").to_owned(),
            requirement: accept(requirement.ok_or(Fault::Damaged("requirement"))?)?,
        })
    }

    /// The content of an order has changed: all votes go and it is a draft again (BUS-021),
    /// until it is sent with [`BusinessModule::create_order`] under its new hash.
    #[expect(dead_code, reason = "for the part that owns files")]
    pub(crate) async fn change_order(
        &self,
        tx: &mut Tx<'_>,
        content_id: &str,
        content_hash: &str,
        amount: Money,
    ) -> Result<(), Fault> {
        let params = (content_id, content_hash, amount.minor_units());
        let row = tx.optional::<ChangeOrder>(params).await?;
        let told = parsed(&row.ok_or(Fault::Damaged("answer"))?.0)?;
        match said(&told, "outcome") {
            "OK" => Ok(()),
            other => Err(refused(other)),
        }
    }
}
