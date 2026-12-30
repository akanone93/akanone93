// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Tips from the rules of `insight.tipRules` (`INS-061`). A rule can only speak of the person's
//! own budgets and recurring payments, and none of a category of `finance` or `income`, so none
//! can advise on an investment, a loan or a product of others; its text is the page's. A
//! customer can hide a tip (`insight.DismissTip`).

use jiff::civil::Date;
use kit_contract::Admitted;
use kit_db::{Cause, Context, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::PartyId;

use crate::bounds::{one_more, whole};
use crate::calendar::add_months;
use crate::category::{exists, is_main};
use crate::gate::hold;
use crate::module::session_party;
use crate::once::Once;
use crate::queries::{AddTip, Budgets, HideTip, Recurring, Spent, Tips};
use crate::{DismissTipRequest, DismissTipResponse, Fault, InsightModule, Settings, op};

/// What makes a tip apply.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TipKind {
    /// A category takes at least this share of the spending of the last three full months and
    /// has no budget.
    BudgetFor {
        /// A spending category or main category.
        category: String,
        /// Percent of all spending, 1 to 100.
        share_percent: u32,
    },
    /// At least this many recurring payments run.
    ManyRecurring {
        /// The number, at least 1.
        at_least: u32,
    },
}

/// One tip of the rules.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TipRule {
    /// The code of its text, beginning with `tip.`.
    pub code: String,
    /// When it applies.
    pub kind: TipKind,
}

/// `insight.tipRules`, in the order in which they are tried.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TipRules {
    /// The rules.
    pub rules: Vec<TipRule>,
}

impl TipRules {
    pub(crate) fn valid(&self) -> bool {
        self.rules.len() <= 100
            && self.rules.iter().all(|rule| {
                let code = rule.code.strip_prefix("tip.");
                let formed = code.is_some_and(|code| {
                    (1..=80).contains(&code.len())
                        && code
                            .bytes()
                            .all(|b| b.is_ascii_lowercase() || b"._".contains(&b))
                });
                formed
                    && match &rule.kind {
                        TipKind::BudgetFor {
                            category,
                            share_percent,
                        } => {
                            (exists(category) || is_main(category))
                                && !category.starts_with("income")
                                && !category.starts_with("finance")
                                && (1..=100).contains(share_percent)
                        }
                        TipKind::ManyRecurring { at_least } => *at_least >= 1,
                    }
            })
    }
}

/// What the rules are tried against.
struct Facts {
    spent: Vec<(String, String, String, i64)>,
    budgets: Vec<String>,
    recurring: usize,
}

impl Facts {
    fn applies(&self, kind: &TipKind, currency: &str) -> bool {
        match kind {
            TipKind::ManyRecurring { at_least } => {
                u32::try_from(self.recurring).is_ok_and(|n| n >= *at_least)
            }
            TipKind::BudgetFor {
                category,
                share_percent,
            } => {
                let under = |of: &str| {
                    of == category || of.split_once('.').is_some_and(|(main, _)| main == category)
                };
                if self.budgets.iter().any(|b| b == category || b == "total") {
                    return false;
                }
                let mine = self.spent.iter().filter(|row| row.2 == currency);
                let mut all = 0_i128;
                let mut part = 0_i128;
                for row in mine {
                    all = all.saturating_add(i128::from(row.3));
                    if under(&row.1) {
                        part = part.saturating_add(i128::from(row.3));
                    }
                }
                all > 0
                    && part.saturating_mul(100) >= all.saturating_mul(i128::from(*share_percent))
            }
        }
    }
}

async fn facts(tx: &mut Tx<'_>, party: &str, today: Date, bound: u32) -> Result<Facts, Fault> {
    let first = today.first_of_month();
    let from = add_months(first, -3)?.to_string();
    let to = first.yesterday().map_err(|_| Fault::Damaged("day"))?;
    let params = (party, &*from, &*to.to_string(), one_more(bound));
    let spent = whole(tx.all::<Spent>(params).await?, bound)?;
    let budgets = tx.all::<Budgets>((party,)).await?;
    let budgets = budgets.into_iter().filter(|row| row.9 != "ended");
    let recurring = tx.all::<Recurring>((party,)).await?;
    Ok(Facts {
        spent,
        budgets: budgets.map(|row| row.1).collect(),
        recurring: recurring
            .iter()
            .filter(|row| matches!(row.7.as_str(), "detected" | "confirmed"))
            .count(),
    })
}

/// Offers the first rule that applies and was never offered, where the week has no new one.
async fn offer(
    tx: &mut Tx<'_>,
    (party, number): (PartyId, i64),
    today: Date,
    rules: &Settings,
) -> Result<(), Fault> {
    let id = party.to_string();
    hold(tx, &id, number).await?;
    let day = today.to_string();
    let offered = tx.all::<Tips>((&id, &day)).await?;
    if offered.iter().any(|row| row.1) {
        return Ok(());
    }
    let facts = facts(tx, &id, today, rules.sum_rows).await?;
    let found = rules.tip_rules.rules.iter().find(|rule| {
        !offered.iter().any(|row| row.0 == rule.code)
            && facts.applies(&rule.kind, rules.currency.code())
    });
    if let Some(rule) = found {
        tx.run::<AddTip>((&id, &rule.code, number, &day)).await?;
    }
    Ok(())
}

impl InsightModule {
    /// `insight.DismissTip`: hides one tip of the own person. A tip that was never offered to
    /// the person looks like one that does not exist.
    pub(crate) async fn dismiss(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::DismissTip>,
        request: &DismissTipRequest,
    ) -> Result<DismissTipResponse, Fault> {
        let party = session_party(admitted)?;
        let number = self.gate_change("insight.DismissTip", tx, party).await?;
        let once = Once::of(admitted, request)?;
        if let Some(first) = once.first(tx).await? {
            return Ok(first);
        }
        let person = party.to_string();
        self.boundaries.step_boundary(Boundary::new(
            "insight.DismissTip",
            "hide",
            Moment::BeforeChange,
        ));
        let code = request.tip_code.as_str();
        let found = tx.optional::<HideTip>((&person, code)).await?;
        if found != Some((true,)) {
            return Err(Fault::not_found());
        }
        let answer = DismissTipResponse {
            tip_code: request.tip_code.clone(),
        };
        once.keep(tx, (&person, number), &answer).await?;
        Ok(answer)
    }

    /// Part of the daily job.
    pub(crate) async fn offer_tip(
        &self,
        ctx: &mut Context,
        of: (PartyId, i64),
        today: Date,
    ) -> Result<(), Fault> {
        if self.settings.tip_rules.rules.is_empty() {
            return Ok(());
        }
        self.boundaries.step_boundary(Boundary::new(
            "insight.Forecast",
            "tip",
            Moment::BeforeChange,
        ));
        let settings = self.settings.clone();
        ctx.transaction_boxed(Cause::operation("insight.Forecast"), |tx| {
            let settings = settings.clone();
            Box::pin(async move { offer(tx, of, today, &settings).await })
        })
        .await
    }
}
