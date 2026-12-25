// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Taking in a new version of the rules: tried on its test set before it may classify
//! (`INS-015`).

use aws_lc_rs::digest::{SHA256, digest};
use kit_db::{Cause, Context};
use kit_flow::{Boundary, Moment};

use crate::queries::{AddRules, RulesDigest};
use crate::{Fault, InsightError, InsightModule, Sample};

pub(crate) fn hex(bytes: &[u8]) -> String {
    use core::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut text, byte| {
        // Writing into a text does not fail.
        let _ = write!(text, "{byte:02x}");
        text
    })
}

impl InsightModule {
    pub(crate) fn rules_digest(&self) -> String {
        let written = format!("{:?}", self.settings.rules);
        hex(digest(&SHA256, written.as_bytes()).as_ref())
    }

    /// Takes in the rules of the settings, which count only after this.
    ///
    /// # Errors
    /// `RulesBelowQuality` where less than 90% of the value of the test set is assigned
    /// correctly; an invalid request where the version already names other rules.
    pub async fn admit_rules(&self, ctx: &mut Context, test_set: &[Sample]) -> Result<(), Fault> {
        let (correct, total) = self
            .settings
            .rules
            .tried(test_set)
            .ok_or(InsightError::RulesBelowQuality)?;
        let ten = i128::from(correct).saturating_mul(10);
        let enough = total > 0 && ten >= i128::from(total).saturating_mul(9);
        if !enough {
            return Err(InsightError::RulesBelowQuality.into());
        }
        let version =
            i32::try_from(self.settings.rules.version).map_err(|_| Fault::invalid("version"))?;
        let digest = self.rules_digest();
        self.boundaries.step_boundary(Boundary::new(
            "insight.AdmitRules",
            "admit",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("insight.AdmitRules"), |tx| {
            let digest = digest.clone();
            Box::pin(async move {
                tx.run::<AddRules>((version, &digest, correct, total))
                    .await?;
                let stored = tx.optional::<RulesDigest>((version,)).await?;
                if stored.is_none_or(|row| row.0 != digest) {
                    return Err(Fault::invalid("version"));
                }
                Ok(())
            })
        })
        .await
    }
}
