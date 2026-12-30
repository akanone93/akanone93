// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `insight.GetQuality`: figures over all entries, nothing about a person.

use kit_db::Context;
use kit_money::Ppm;

use crate::queries::{LatestRules, Quality};
use crate::{Fault, GetQualityResponse, InsightModule};

fn share(part: i64, whole: i64) -> Result<Ppm, Fault> {
    let parts = i128::from(part)
        .checked_mul(1_000_000)
        .and_then(|product| product.checked_div(i128::from(whole.max(1))));
    let parts = parts.and_then(|parts| i32::try_from(parts).ok());
    parts
        .and_then(|parts| Ppm::new(parts).ok())
        .ok_or(Fault::Damaged("share"))
}

impl InsightModule {
    pub(crate) async fn quality(&self, ctx: &mut Context) -> Result<GetQualityResponse, Fault> {
        let (counts, rules) = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let counts = rx.optional::<Quality>(()).await?;
                    let rules = rx.optional::<LatestRules>(()).await?;
                    Ok::<_, Fault>((counts, rules))
                })
            })
            .await?;
        let (total, corrected) = counts.ok_or(Fault::Damaged("counts"))?;
        let test_share = rules.map(|row| share(row.1, row.2)).transpose()?;
        let rules_version = rules
            .map(|row| u32::try_from(row.0).map_err(|_| Fault::Damaged("version")))
            .transpose()?;
        Ok(GetQualityResponse {
            corrected_share: share(corrected, total)?,
            test_share,
            rules_version,
            forecast_errors: self.errors(ctx).await?.into_iter().map(|e| e.0).collect(),
        })
    }
}
