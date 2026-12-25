// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The one place that decides whether a user may do something (`BUS-002`, `BUS-019`): state of
//! the company and of the user, right by name, account scope and ceiling. What is not granted
//! here is refused. Which names open an operation stands in its declaration, which is made from
//! the table of §10.2.

use kit_contract::{Declared, Wire};
use kit_db::{Context, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::PartyId;
use kit_money::Money;
use serde_json::Value;

use crate::queries::MemberFor;
use crate::{BusinessAction, BusinessError, BusinessModule, BusinessRight, Fault};

/// Who calls: a signed-in person and the organisation for which this session acts (`BUS-004`).
#[derive(Clone, Copy)]
pub(crate) struct Acting {
    pub(crate) organisation: PartyId,
    pub(crate) person: PartyId,
}

/// The person in the company, as the database says it now.
#[expect(clippy::struct_excessive_bools, reason = "the columns of one row")]
pub(crate) struct Member {
    pub(crate) account: String,
    pub(crate) account_state: String,
    pub(crate) wallets: Vec<String>,
    /// Empty for somebody who is no user of the company.
    pub(crate) state: String,
    pub(crate) owner: bool,
    pub(crate) administer: bool,
    pub(crate) external: bool,
    /// Company software. An answer that does not say `false` is taken as software.
    pub(crate) technical: bool,
    pub(crate) rights: Vec<BusinessRight>,
}

/// What the operation touches: an account of the company and an amount, where it has them.
#[derive(Clone, Copy, Default)]
pub(crate) struct Touches<'a> {
    pub(crate) wallet: Option<&'a str>,
    pub(crate) amount: Option<Money>,
}

fn covers(right: &BusinessRight, touches: Touches<'_>) -> bool {
    let scoped = touches.wallet.is_none_or(|wallet| {
        right.all_accounts || right.wallet_scope.iter().any(|w| w.to_string() == wallet)
    });
    let within = match (touches.amount, right.max_amount) {
        (Some(amount), Some(ceiling)) => {
            amount.currency() == ceiling.currency() && amount.minor_units() <= ceiling.minor_units()
        }
        _ => true,
    };
    scoped && within
}

fn holds_action(member: &Member, service: &str, action: &str, touches: Touches<'_>) -> bool {
    let of_outside = matches!(action, "view" | "export");
    if member.external && !of_outside {
        return false;
    }
    member.rights.iter().any(|right| {
        right.service.code() == service
            && right
                .actions
                .iter()
                .any(|a: &BusinessAction| a.code() == action)
            && covers(right, touches)
    })
}

/// Whether this name of §10.2 is the user's, for this account and amount.
fn grants(member: &Member, name: &str, touches: Touches<'_>) -> bool {
    // Software never approves or administers (BUS-101).
    let of_persons = matches!(
        name,
        "company.user" | "company.manage" | "company.owner" | "company.debits"
    ) || name.ends_with(".approve");
    if member.technical && of_persons {
        return false;
    }
    match name {
        "company.user" => true,
        "company.manage" => member.administer && !member.external,
        "company.owner" => member.owner,
        // Who approves salaries must see them (BUS-050).
        "company.salary.approve" => {
            holds_action(member, "salary", "approve", touches)
                && holds_action(member, "salary", "view", touches)
        }
        _ => name
            .strip_prefix("company.")
            .and_then(|rest| rest.split_once('.'))
            .is_some_and(|(service, action)| holds_action(member, service, action, touches)),
    }
}

impl Member {
    /// Whether an active user holds one of these names. A change needs an active company.
    pub(crate) fn may(&self, names: &[&str], changes: bool, touches: Touches<'_>) -> bool {
        let company = if changes {
            self.account_state == "active"
        } else {
            self.account_state != "closed"
        };
        company && self.state == "active" && names.iter().any(|n| grants(self, n, touches))
    }

    pub(crate) fn read(text: &str) -> Result<Self, Fault> {
        let damaged = || Fault::Damaged("member");
        let value: Value = serde_json::from_str(text).map_err(|_| damaged())?;
        let word = |key: &str| value.get(key).and_then(Value::as_str).unwrap_or_default();
        let flag = |key: &str| value.get(key).and_then(Value::as_bool).unwrap_or(false);
        let list = |key: &str| value.get(key).and_then(Value::as_array).cloned();
        let rights = list("rights").unwrap_or_default();
        let rights = rights.into_iter().map(BusinessRight::accept);
        Ok(Self {
            account: word("account").to_owned(),
            account_state: word("account_state").to_owned(),
            wallets: list("wallets")
                .unwrap_or_default()
                .iter()
                .filter_map(|w| w.as_str().map(str::to_owned))
                .collect(),
            state: word("state").to_owned(),
            owner: flag("owner"),
            administer: flag("administer"),
            external: flag("external"),
            technical: value.get("technical").and_then(Value::as_bool) != Some(false),
            rights: rights.collect::<Result<_, _>>().map_err(|_| damaged())?,
        })
    }
}

/// The code of the relation that `parties` is asked for.
pub(crate) fn relation_code(names: &[&str]) -> &'static str {
    let ends = |end: &str| names.iter().any(|name| name.ends_with(end));
    if ends(".manage") || ends(".owner") {
        "manage"
    } else if ends(".approve") {
        "approve"
    } else if ends(".create") || ends(".export") || ends(".debits") {
        "operate"
    } else {
        "view"
    }
}

pub(crate) fn names_of<O: Declared>() -> Vec<&'static str> {
    O::OPERATION.of_others().collect()
}

/// The member in the transaction of the caller; a change holds the account until it ends.
pub(crate) async fn member_in(tx: &mut Tx<'_>, who: Acting, lock: bool) -> Result<Member, Fault> {
    let (org, person) = (who.organisation.to_string(), who.person.to_string());
    let row = tx.optional::<MemberFor>((&org, &person, lock)).await?;
    let text = row.and_then(|row| row.0).ok_or(Fault::not_allowed())?;
    Member::read(&text)
}

impl BusinessModule {
    /// Asked inside the transaction that writes: the rights of this moment count, and no other
    /// change of the company runs until the transaction ends.
    pub(crate) async fn require_in(
        &self,
        tx: &mut Tx<'_>,
        who: Acting,
        names: &[&str],
        touches: Touches<'_>,
    ) -> Result<Member, Fault> {
        let member = member_in(tx, who, true).await?;
        if !member.may(names, true, touches) {
            return Err(BusinessError::RightMissing.into());
        }
        // Software reaches only its own operations (§10.2), which ask for it by themselves.
        if member.technical {
            return Err(BusinessError::RightMissing.into());
        }
        let code = relation_code(names);
        self.others
            .check_right_in(tx, who.person, who.organisation, code)
            .await?;
        Ok(member)
    }

    /// The same for an operation that only reads.
    pub(crate) async fn require(
        &self,
        ctx: &mut Context,
        who: Acting,
        names: &[&str],
    ) -> Result<Member, Fault> {
        let member = self.require_or_software(ctx, who, names).await?;
        if member.technical {
            return Err(BusinessError::RightMissing.into());
        }
        Ok(member)
    }

    /// For `ListDeliveries`, the one reading that §10.2 also gives to company software.
    pub(crate) async fn require_or_software(
        &self,
        ctx: &mut Context,
        who: Acting,
        names: &[&str],
    ) -> Result<Member, Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "business.Read",
            "member",
            Moment::BeforeChange,
        ));
        let member = ctx
            .transaction_boxed(kit_db::Cause::operation("business.Read"), |tx| {
                Box::pin(async move { member_in(tx, who, false).await })
            })
            .await?;
        if !member.may(names, false, Touches::default()) {
            return Err(BusinessError::RightMissing.into());
        }
        // Software is no relation of `parties`: its rights are those the company gave it.
        if member.technical {
            return Ok(member);
        }
        let code = relation_code(names);
        self.others
            .check_right(who.person, who.organisation, code)
            .await?;
        Ok(member)
    }
}

#[cfg(test)]
#[path = "access_tests.rs"]
mod tests;
