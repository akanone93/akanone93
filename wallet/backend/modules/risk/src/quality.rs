// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The report per rule of the set in force (`RSK-102`, `RSK-103`).

use kit_contract::{Admitted, Code, Token};
use kit_db::Context;
use kit_errors::GeneralError;
use kit_money::{Currency, Money};

use crate::fault::Fault;
use crate::queries::RuleQuality;
use crate::{GetRuleQualityRequest, GetRuleQualityResponse, RiskModule, RiskRuleQuality, op};

fn count(value: i64) -> Result<u64, Fault> {
    u64::try_from(value).map_err(|_| Fault::Damaged)
}

impl RiskModule {
    pub(crate) async fn rule_quality(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::GetRuleQuality>,
        request: GetRuleQualityRequest,
    ) -> Result<GetRuleQualityResponse, Fault> {
        let settings = self.ports.settings();
        let set = self
            .in_force()
            .ok_or(Fault::Own(crate::RiskError::DecisionNotAvailable))?;
        let currency = Currency::parse(&settings.currency).map_err(|_| Fault::Damaged)?;
        let size = usize::try_from(settings.page(request.page_size)).map_err(|_| Fault::Damaged)?;
        let pack = request.pack.as_ref().map(Code::as_str);
        let after = request.page_token.as_ref().map(Token::as_str);
        let now = self.clock.now();
        let age = i64::from(settings.rule_review_seconds).saturating_mul(1_000);
        let mut rules: Vec<_> = set
            .rules
            .rules
            .iter()
            .filter(|rule| pack.is_none_or(|pack| rule.pack == pack))
            .filter(|rule| after.is_none_or(|after| rule.id.as_str() > after))
            .map(|rule| (rule.id.clone(), rule.from))
            .collect();
        rules.sort_unstable();
        let more = rules.len() > size;
        rules.truncate(size);
        let ids: Vec<String> = rules.iter().map(|(id, _)| id.clone()).collect();
        let (ids_ref, seconds) = (
            &ids,
            i32::try_from(settings.rule_review_seconds).map_err(|_| Fault::Damaged)?,
        );
        let rows = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    rx.all::<RuleQuality>((ids_ref.as_slice(), seconds))
                        .await
                        .map_err(Fault::from)
                })
            })
            .await?;
        let mut report = Vec::with_capacity(rows.len());
        for (id, hits, confirmed, false_hits, open, missed, saved, recent) in rows {
            // A rule younger than the review age has not had its time yet.
            let old = rules
                .iter()
                .any(|(rule, from)| *rule == id && now.unix_millis().saturating_sub(*from) >= age);
            report.push(RiskRuleQuality {
                rule_id: Code::parse(&id).map_err(|_| Fault::Damaged)?,
                hits: count(hits)?,
                confirmed: count(confirmed)?,
                false_hits: count(false_hits)?,
                open: count(open)?,
                missed: count(missed)?,
                value_saved: Money::new(currency, saved),
                review_due: old && !recent,
            });
        }
        let next = ids.last().filter(|_| more);
        let next_page_token = next
            .map(|id| Token::parse(id))
            .transpose()
            .map_err(|_| Fault::General(GeneralError::StoppedForSafety))?;
        Ok(GetRuleQualityResponse {
            rules: report,
            next_page_token,
            as_of: now,
        })
    }
}
