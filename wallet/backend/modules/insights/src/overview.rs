// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `insight.GetOverview`: the state, and without consent what would be calculated and from
//! which data, with figures that are marked as examples (`INS-002`).

use kit_contract::{Admitted, Code};
use kit_db::Context;
use kit_money::{Currency, Money};

use crate::gate::Standing;
use crate::module::session_party;
use crate::{Fault, GetOverviewResponse, InsightExample, InsightModule, InsightState, op};

fn codes(words: &[&str]) -> Result<Vec<Code>, Fault> {
    let parsed = words.iter().map(|word| Code::parse(word));
    parsed
        .collect::<Result<_, _>>()
        .map_err(|_| Fault::Damaged("code"))
}

/// Figures that belong to nobody.
fn examples(currency: Currency) -> Result<Vec<InsightExample>, Fault> {
    let rows = [
        ("food.groceries", 25_000),
        ("transport.public", 8_000),
        ("housing.rent", 90_000),
    ];
    rows.into_iter()
        .map(|(category, minor)| {
            Ok(InsightExample {
                category: Code::parse(category).map_err(|_| Fault::Damaged("code"))?,
                amount: Money::new(currency, minor),
                example: true,
            })
        })
        .collect()
}

impl InsightModule {
    fn explanation(&self, state: InsightState) -> Result<GetOverviewResponse, Fault> {
        Ok(GetOverviewResponse {
            state,
            calculated: codes(&["categories", "spending_views", "budgets"])?,
            data_used: codes(&["account_history"])?,
            consent_purpose: Some(codes(&["insights"])?.pop().ok_or(Fault::Damaged("code"))?),
            examples: examples(self.settings.currency)?,
            totals: Vec::new(),
            as_of: None,
        })
    }

    pub(crate) async fn overview(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetOverview>,
    ) -> Result<GetOverviewResponse, Fault> {
        let party = session_party(admitted)?;
        let found = self.analysis(ctx, &party.to_string()).await?;
        if found.state == InsightState::Erasing {
            return self.explanation(InsightState::Erasing);
        }
        let standing = self.standing("insight.GetOverview", party).await;
        let Standing::Allowed(record) = standing else {
            return self.explanation(InsightState::Off);
        };
        let ours = found.record.as_deref() == Some(record.to_string().as_str());
        if found.state != InsightState::Off && !ours {
            return self.explanation(InsightState::Off);
        }
        let state = match found.state {
            InsightState::Ready => InsightState::Ready,
            _ => InsightState::Building,
        };
        let as_of = found
            .synced_to
            .as_deref()
            .map(crate::module::instant)
            .transpose()?;
        Ok(GetOverviewResponse {
            state,
            calculated: Vec::new(),
            data_used: Vec::new(),
            consent_purpose: None,
            examples: Vec::new(),
            totals: Vec::new(),
            as_of,
        })
    }
}
