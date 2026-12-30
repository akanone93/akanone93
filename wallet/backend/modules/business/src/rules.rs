// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Approval rules, substitutes and own values of a company (BUS-010, BUS-014, BUS-016,
//! BUS-025). What loosens a protection waits for a second administrator (BUS-015).

use std::collections::BTreeMap;
use std::time::Duration;

use kit_contract::{Admitted, Approval, Code, Token, Wire};
use kit_db::{Cause, Context, Tx};
use kit_flow::{Boundary, Moment};
use serde_json::{Value, json};

use crate::access::{Acting, Member, Touches, names_of};
use crate::changes::Asked;
use crate::module::{acting, read_answer};
use crate::once::Once;
use crate::orders::parsed;
use crate::queries::{KeepProof, OwnOptions, Tighten, TryTheRules};
use crate::register::confirmed;
use crate::{
    BusinessChangeState, BusinessModule, BusinessOption, BusinessRule, Fault, SetOptionsRequest,
    SetOptionsResponse, SetRulesRequest, SetRulesResponse, SetSubstituteRequest,
    SetSubstituteResponse, TryRulesRequest, TryRulesResponse, op,
};

const DAY: u64 = 86_400;

/// The rules as the database holds them, if each can be met and names own accounts only.
fn checked(member: &Member, rules: &[BusinessRule]) -> Result<Value, Fault> {
    let invalid = || Fault::invalid("rules");
    for rule in rules {
        let own = rule
            .wallet_ids
            .iter()
            .all(|w| member.wallets.contains(&w.to_string()));
        if !own {
            return Err(Fault::not_found());
        }
        let persons = rule.required_total <= 100
            && rule.required_a <= 100
            && rule.required_b <= 100
            && rule.required_total >= 1;
        let band = match (rule.amount_from, rule.amount_to) {
            (Some(from), Some(to)) => {
                from.currency() == to.currency() && from.minor_units() <= to.minor_units()
            }
            _ => true,
        };
        let positive = [rule.amount_from, rule.amount_to]
            .iter()
            .all(|amount| amount.is_none_or(|a| a.minor_units() >= 0));
        if !persons || !band || !positive {
            return Err(invalid());
        }
    }
    Ok(Value::Array(rules.iter().map(Wire::write).collect()))
}

const PLAN: &str = "business.reminderPlan";

/// A reminder plan as the database keeps it: `none`, or up to five days after the due date
/// from 1 to 365, rising, joined by `-`; three digits for each, the first lowest.
fn packed(text: &str) -> Option<u64> {
    if text == "none" {
        return Some(0);
    }
    let (mut all, mut place, mut last) = (0_u64, 1_u64, 0_u64);
    for (at, day) in text.split('-').enumerate() {
        let day: u64 = day.parse().ok()?;
        if at >= 5 || day <= last || day > 365 {
            return None;
        }
        all = all.checked_add(day.checked_mul(place)?)?;
        place = place.checked_mul(1000)?;
        last = day;
    }
    Some(all)
}

fn plan_text(mut plan: u64) -> String {
    let mut days = Vec::new();
    while plan > 0 {
        days.push((plan % 1000).to_string());
        plan /= 1000;
    }
    if days.is_empty() {
        return "none".to_owned();
    }
    days.join("-")
}

fn waits(asked: Asked) -> SetRulesResponse {
    SetRulesResponse {
        change_id: asked.id,
        state: BusinessChangeState::Waiting,
        effective_at: asked.effective_at,
        content_hash: Some(asked.hash),
    }
}

impl BusinessModule {
    /// The value of the institution of a setting that a company may make stricter, in seconds.
    fn base(&self, key: &str) -> Option<(u64, u64, u64)> {
        let secs = |d: Duration| d.as_secs();
        let lifetime = secs(self.settings.approval_lifetime);
        let wait = secs(self.settings.supplier_wait);
        let remind = secs(self.settings.reminder_after);
        let urgent = secs(self.settings.urgent_reminder_after);
        // The lowest and highest value of the company, and that of the institution.
        match key {
            "business.approvalLifetime" => Some((3600, lifetime, lifetime)),
            "business.supplierWait" => Some((wait, 7 * DAY, wait)),
            "business.reminderAfter" => Some((1800, remind, remind)),
            "business.urgentReminderAfter" => Some((900, urgent, urgent)),
            "business.lateShift" => Some((DAY, 90 * DAY, 14 * DAY)),
            // The limit of the country is not known here: nothing above zero.
            "business.technicalDailyLimit" => Some((0, 0, 0)),
            _ => None,
        }
    }

    /// Proposes a change and keeps the confirmation of the proposer with it.
    #[expect(clippy::too_many_arguments, reason = "the columns of one change")]
    pub(crate) async fn ask_confirmed<O: kit_contract::Declared>(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<O>,
        who: Acting,
        account: &str,
        kind: &'static str,
        item: String,
        payload: &Value,
    ) -> Result<Asked, Fault> {
        let asked = self
            .ask_change(tx, who, account, kind, item, payload)
            .await?;
        let approved = admitted.evidence().approval().ok_or(Fault::not_allowed())?;
        let proof = confirmed(who.person, approved)?;
        let (change, person) = (asked.id.to_string(), who.person.to_string());
        let approval = proof.approval.to_string();
        let content = approved.content().as_str();
        let params = (account, &*change, &*person, &*approval, content);
        tx.optional::<KeepProof>(params).await?;
        Ok(asked)
    }

    pub(crate) async fn do_set_rules(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::SetRules>,
        request: SetRulesRequest,
    ) -> Result<SetRulesResponse, Fault> {
        let who = acting(admitted)?;
        let once = Once::of(admitted, &request)?;
        if let Some(answer) = once.first(tx).await? {
            return Ok(answer);
        }
        let names = names_of::<op::SetRules>();
        let member = self.require_in(tx, who, &names, Touches::default()).await?;
        let payload = json!({ "rules": checked(&member, &request.rules)? });
        let asked = self
            .ask_confirmed(
                tx,
                admitted,
                who,
                &member.account,
                "rules",
                "rules".to_owned(),
                &payload,
            )
            .await?;
        let answer = waits(asked);
        once.keep(tx, &answer).await?;
        self.boundaries.step_boundary(Boundary::new(
            "business.SetRules",
            "set_rules",
            Moment::BeforeChange,
        ));
        Ok(answer)
    }

    pub(crate) async fn do_set_substitute(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::SetSubstitute>,
        request: SetSubstituteRequest,
    ) -> Result<SetSubstituteResponse, Fault> {
        let who = acting(admitted)?;
        let once = Once::of(admitted, &request)?;
        if let Some(answer) = once.first(tx).await? {
            return Ok(answer);
        }
        let names = names_of::<op::SetSubstitute>();
        let member = self.require_in(tx, who, &names, Touches::default()).await?;
        let (from, to) = (request.from_party.to_string(), request.to_party.to_string());
        if from == to {
            return Err(Fault::invalid("to_party"));
        }
        let (first, last) = (request.from_date.to_string(), request.to_date.to_string());
        if last < first {
            return Err(Fault::invalid("to_date"));
        }
        let payload = json!({ "from": from, "to": to, "fromDate": first, "toDate": last });
        let item = format!("substitute:{from}");
        let asked = self
            .ask_confirmed(
                tx,
                admitted,
                who,
                &member.account,
                "substitute",
                item,
                &payload,
            )
            .await?;
        let answer = SetSubstituteResponse {
            change_id: asked.id,
            state: BusinessChangeState::Waiting,
            effective_at: asked.effective_at,
            content_hash: Some(asked.hash),
        };
        once.keep(tx, &answer).await?;
        self.boundaries.step_boundary(Boundary::new(
            "business.SetSubstitute",
            "set_substitute",
            Moment::BeforeChange,
        ));
        Ok(answer)
    }

    /// The requested values within their bounds, each key once.
    fn values(&self, options: &[BusinessOption]) -> Result<BTreeMap<String, u64>, Fault> {
        let mut values = BTreeMap::new();
        for option in options {
            let key = option.key.as_str();
            let value = if key == PLAN {
                packed(option.value.as_str()).ok_or(Fault::invalid("options"))?
            } else {
                let (low, high, _) = self.base(key).ok_or(Fault::invalid("options"))?;
                let value: u64 = option
                    .value
                    .as_str()
                    .parse()
                    .map_err(|_| Fault::invalid("options"))?;
                if !(low..=high).contains(&value) {
                    return Err(Fault::invalid("options"));
                }
                value
            };
            if values.insert(key.to_owned(), value).is_some() {
                return Err(Fault::invalid("options"));
            }
        }
        if values.is_empty() {
            return Err(Fault::invalid("options"));
        }
        Ok(values)
    }

    async fn own_values(tx: &mut Tx<'_>, account: &str) -> Result<BTreeMap<String, u64>, Fault> {
        let row = tx.optional::<OwnOptions>((account,)).await?;
        let value = parsed(&row.ok_or(Fault::Damaged("options"))?.0)?;
        let entries = value.as_object().ok_or(Fault::Damaged("options"))?;
        Ok(entries
            .iter()
            .filter_map(|(key, v)| v.as_u64().map(|v| (key.clone(), v)))
            .collect())
    }

    fn listed(own: &BTreeMap<String, u64>) -> Result<Vec<BusinessOption>, Fault> {
        let damaged = |_| Fault::Damaged("options");
        own.iter()
            .map(|(key, value)| {
                Ok(BusinessOption {
                    key: Code::parse(key).map_err(damaged)?,
                    value: Token::parse(&if key == PLAN {
                        plan_text(*value)
                    } else {
                        value.to_string()
                    })
                    .map_err(damaged)?,
                })
            })
            .collect()
    }

    /// Whether a value loosens what holds now: a longer lifetime, a shorter wait for a
    /// supplier, a higher limit of software.
    fn loosens(&self, own: &BTreeMap<String, u64>, key: &str, value: u64) -> bool {
        let now = own.get(key).copied();
        let now = now.or_else(|| self.base(key).map(|b| b.2)).unwrap_or(0);
        match key {
            "business.approvalLifetime" | "business.technicalDailyLimit" => value > now,
            "business.supplierWait" => value < now,
            _ => false,
        }
    }

    pub(crate) async fn do_set_options(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::SetOptions>,
        request: SetOptionsRequest,
    ) -> Result<SetOptionsResponse, Fault> {
        let who = acting(admitted)?;
        let once = Once::of(admitted, &request)?;
        if let Some(answer) = once.first(tx).await? {
            return Ok(answer);
        }
        let names = names_of::<op::SetOptions>();
        let member = self.require_in(tx, who, &names, Touches::default()).await?;
        let values = self.values(&request.options)?;
        let own = Self::own_values(tx, &member.account).await?;
        let loosens = values.iter().any(|(k, v)| self.loosens(&own, k, *v));
        let answer = if loosens {
            admitted
                .demand(&[Approval::ApprovePlus])
                .map_err(Fault::General)?;
            let payload = json!({ "options": values });
            let item = "options".to_owned();
            let asked = self
                .ask_confirmed(
                    tx,
                    admitted,
                    who,
                    &member.account,
                    "options",
                    item,
                    &payload,
                )
                .await?;
            SetOptionsResponse {
                change_id: Some(asked.id),
                options: Self::listed(&own)?,
                content_hash: Some(asked.hash),
            }
        } else {
            self.set_now(tx, who, &member.account, &values).await?;
            SetOptionsResponse {
                change_id: None,
                options: Self::listed(&Self::own_values(tx, &member.account).await?)?,
                content_hash: None,
            }
        };
        once.keep(tx, &answer).await?;
        self.boundaries.step_boundary(Boundary::new(
            "business.SetOptions",
            "set_options",
            Moment::BeforeChange,
        ));
        Ok(answer)
    }

    async fn set_now(
        &self,
        tx: &mut Tx<'_>,
        who: Acting,
        account: &str,
        values: &BTreeMap<String, u64>,
    ) -> Result<(), Fault> {
        let base: BTreeMap<&str, u64> = values
            .keys()
            .filter_map(|key| self.base(key).map(|b| (key.as_str(), b.2)))
            .collect();
        let (values, base) = (json!(values).to_string(), json!(base).to_string());
        let person = who.person.to_string();
        let params = (account, &*person, &*values, &*base);
        match tx.optional::<Tighten>(params).await? {
            Some((true,)) => Ok(()),
            _ => Err(Fault::changed()),
        }
    }

    pub(crate) async fn do_try_rules(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::TryRules>,
        request: TryRulesRequest,
    ) -> Result<TryRulesResponse, Fault> {
        let names = names_of::<op::TryRules>();
        let member = self.require(ctx, acting(admitted)?, &names).await?;
        let rules = checked(&member, &request.rules)?.to_string();
        let users: Vec<Value> = request.users.iter().map(Wire::write).collect();
        let users = Value::Array(users).to_string();
        let currency = request
            .rules
            .iter()
            .find_map(|rule| rule.amount_from.or(rule.amount_to))
            .map(|amount| amount.currency().code());
        self.boundaries.step_boundary(Boundary::new(
            "business.Read",
            "rules",
            Moment::BeforeChange,
        ));
        let row = ctx
            .transaction_boxed(Cause::operation("business.Read"), |tx| {
                let (account, rules, users) =
                    (member.account.clone(), rules.clone(), users.clone());
                Box::pin(async move {
                    let params = (&*account, &*rules, &*users, currency);
                    Ok::<_, Fault>(tx.optional::<TryTheRules>(params).await?)
                })
            })
            .await?;
        read_answer(&row.ok_or(Fault::Damaged("answer"))?.0)
    }
}
