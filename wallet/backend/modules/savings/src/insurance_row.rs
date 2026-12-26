// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Quotes, policies and claims as the database holds them, and as they are shown.

use jiff::civil::Date;
use kit_db::{Cause, Context, Query};
use kit_flow::{Boundary, Moment};
use kit_ids::{PartyId, PrivateTextId, SavingsId, WalletId};
use kit_money::{Currency, Money};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::common::{date, id};
use crate::fault::Fault;
use crate::group_view::{accepted, money_json};
use crate::rules::uuid_text;
use crate::tell::{SavingsEvent, tell};
use crate::{SavingsClaim, SavingsModule, SavingsPolicy};

impl<O> SavingsModule<O> {
    /// Changes one thing under a function of the database and gives its word.
    pub(crate) async fn change<Q>(
        &self,
        ctx: &mut Context,
        step: &'static str,
        args: Value,
    ) -> Result<String, Fault>
    where
        Q: for<'a> Query<Params<'a> = (&'a str,), Row = (String,)>,
    {
        self.boundaries
            .step_boundary(Boundary::new("Insurance", step, Moment::BeforeChange));
        let args = args.to_string();
        ctx.transaction_boxed(Cause::operation("savings.Insurance"), |tx| {
            let args = &args;
            Box::pin(async move {
                let found = tx.optional::<Q>((args.as_str(),)).await?;
                Ok::<_, Fault>(found.ok_or(Fault::Damaged)?.0)
            })
        })
        .await
    }

    /// As `change`, with the event written in the same transaction where the word is `DONE`.
    pub(crate) async fn change_told<Q>(
        &self,
        ctx: &mut Context,
        step: &'static str,
        args: Value,
        (subject, event): (String, SavingsEvent),
    ) -> Result<String, Fault>
    where
        Q: for<'a> Query<Params<'a> = (&'a str,), Row = (String,)>,
    {
        self.boundaries
            .step_boundary(Boundary::new("Insurance", step, Moment::BeforeChange));
        let args = args.to_string();
        ctx.transaction_boxed(Cause::operation("savings.Insurance"), |tx| {
            let args = &args;
            let (subject, event) = (subject.clone(), event.clone());
            Box::pin(async move {
                let found = tx.optional::<Q>((args.as_str(),)).await?;
                let word = found.ok_or(Fault::Damaged)?.0;
                if word == "DONE" {
                    tell(tx, subject, event).await?;
                }
                Ok::<_, Fault>(word)
            })
        })
        .await
    }
}

/// Short for `SavingsModule::change`.
macro_rules! change {
    ($me:expr, $ctx:expr, $query:ty, $step:literal, $args:expr) => {
        $me.change::<$query>($ctx, $step, $args).await
    };
}
pub(crate) use change;

/// Short for `SavingsModule::change_told`.
macro_rules! change_told {
    ($me:expr, $ctx:expr, $query:ty, $step:literal, $args:expr, $subject:expr, $event:expr) => {
        $me.change_told::<$query>($ctx, $step, $args, ($subject.to_string(), $event))
            .await
    };
}
pub(crate) use change_told;

/// The rows of a read query, each as `$row`.
macro_rules! rows {
    ($ctx:expr, $query:ty, $params:expr) => {{
        let params = $params;
        let found = $ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<$query>(params).await?) })
            })
            .await?;
        found
            .iter()
            .map(|(text,)| crate::common::read_row(text))
            .collect::<Result<Vec<_>, Fault>>()
    }};
}
pub(crate) use rows;

#[derive(Clone, Deserialize)]
pub(crate) struct Quote {
    pub(crate) holder_party: String,
    pub(crate) insurer_code: String,
    pub(crate) product_code: String,
    pub(crate) currency: String,
    pub(crate) disclosure_version: u32,
    pub(crate) expires_at: String,
}

#[derive(Clone, Deserialize)]
pub(crate) struct Policy {
    pub(crate) id: String,
    pub(crate) holder_party: String,
    insured_party: String,
    insurer_code: String,
    product_code: String,
    pub(crate) insurer_quote_ref: String,
    currency: String,
    premium: i64,
    frequency: String,
    cover_from: String,
    cover_to: String,
    disclosure_version: u32,
    pub(crate) source_wallet: String,
    pub(crate) auto_renew: bool,
    pub(crate) mandate_id: Option<String>,
    pub(crate) cancel_asked: bool,
    pub(crate) next_premium_on: Option<String>,
    pub(crate) state: String,
    pub(crate) request_content: String,
}

impl Policy {
    pub(crate) fn id(&self) -> Result<SavingsId, Fault> {
        id!(SavingsId, &self.id)
    }

    pub(crate) fn holder(&self) -> Result<PartyId, Fault> {
        id!(PartyId, &self.holder_party)
    }

    pub(crate) fn insured(&self) -> Result<PartyId, Fault> {
        id!(PartyId, &self.insured_party)
    }

    pub(crate) fn source(&self) -> Result<WalletId, Fault> {
        id!(WalletId, &self.source_wallet)
    }

    pub(crate) fn money(&self, units: i64) -> Result<Money, Fault> {
        let currency = Currency::parse(&self.currency).map_err(|_| Fault::Damaged)?;
        Ok(Money::new(currency, units))
    }

    pub(crate) fn premium(&self) -> Result<Money, Fault> {
        self.money(self.premium)
    }

    pub(crate) fn cover_from(&self) -> Result<Date, Fault> {
        date(&self.cover_from)
    }

    pub(crate) fn cover_to(&self) -> Result<Date, Fault> {
        date(&self.cover_to)
    }

    pub(crate) fn shown(&self) -> Result<SavingsPolicy, Fault> {
        let frequency = frequency_word(&self.frequency)?;
        accepted(json!({
            "id": self.id()?.to_string(), "holderPartyId": self.holder()?.to_string(),
            "insuredPartyId": self.insured()?.to_string(), "insurerCode": self.insurer_code,
            "productCode": self.product_code,
            "premium": money_json(&self.currency, self.premium), "frequency": frequency,
            "coverFrom": self.cover_from, "coverTo": self.cover_to,
            "autoRenew": self.auto_renew, "disclosureVersion": self.disclosure_version,
            "state": format!("SAVINGS_POLICY_STATE_{}", self.state.to_uppercase()),
        }))
    }
}

pub(crate) fn frequency_word(word: &str) -> Result<&'static str, Fault> {
    match word {
        "daily" => Ok("SAVINGS_RULE_PERIOD_DAILY"),
        "weekly" => Ok("SAVINGS_RULE_PERIOD_WEEKLY"),
        "monthly" => Ok("SAVINGS_RULE_PERIOD_MONTHLY"),
        _ => Err(Fault::Damaged),
    }
}

#[derive(Clone, Deserialize)]
pub(crate) struct Claim {
    pub(crate) id: String,
    pub(crate) policy_id: String,
    pub(crate) event_date: String,
    answers_ref: String,
    photo_refs: String,
    pub(crate) state: String,
    pub(crate) request_content: String,
}

impl Claim {
    pub(crate) fn policy(&self) -> Result<SavingsId, Fault> {
        id!(SavingsId, &self.policy_id)
    }

    pub(crate) fn answers(&self) -> Result<PrivateTextId, Fault> {
        id!(PrivateTextId, &self.answers_ref)
    }

    pub(crate) fn photos(&self) -> Vec<String> {
        self.photo_refs
            .split_whitespace()
            .map(str::to_owned)
            .collect()
    }

    pub(crate) fn shown(&self) -> Result<SavingsClaim, Fault> {
        accepted(json!({
            "id": self.id, "policyId": self.policy()?.to_string(),
            "state": format!("SAVINGS_CLAIM_STATE_{}", self.state.to_uppercase()),
            "answersRef": self.answers()?.to_string(), "photoRefs": self.photos(),
        }))
    }
}

/// A payment of an insurer that is still to be booked.
#[derive(Clone, Deserialize)]
pub(crate) struct Payment {
    #[serde(rename = "payment_ref")]
    pub(crate) reference: String,
    pub(crate) policy_id: String,
    pub(crate) claim_id: Option<String>,
    pub(crate) amount: i64,
}

/// The UUID of an ID as text.
pub(crate) fn uuid_of(id: SavingsId) -> String {
    uuid_text(id.to_bytes())
}
