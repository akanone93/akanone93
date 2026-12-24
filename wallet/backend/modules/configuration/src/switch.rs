// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The emergency switch (CFG-044, 046, 071). It can only take away: a feature is on where the
//! signed documents say so and the switch does not hold it off.

use kit_contract::{Admitted, Approval, Halt, PersonalText, Refusal};
use kit_db::{Cause, Context, Tx};
use kit_errors::GeneralError;
use kit_ids::Instant;

use crate::activate::halt;
use crate::life::Fault;
use crate::module::{Configuration, code, damaged, in_force, read};
use crate::queries::Switch;
use crate::{ConfigError, ConfigEvent, ConfigFeature, ConfigFeatureChanged, features, op};

/// Who switches, with the second person where there is one.
struct Asked {
    name: String,
    on: bool,
    by: String,
    second: Option<String>,
    reason: String,
}

impl Configuration {
    async fn set(&self, tx: &mut Tx<'_>, asked: &Asked) -> Result<ConfigFeature, Fault> {
        let documents = in_force(tx).await?;
        let named = documents
            .iter()
            .filter(|((kind, _), _)| kind == "features")
            .any(|(_, d)| d.get("features").and_then(|f| f.get(&asked.name)).is_some());
        if !named {
            return Err(Fault::Stopped(GeneralError::NotFound.into()));
        }
        let pack = self.reader.pack();
        let missing = features::missing(&asked.name, &documents, pack, &self.today());
        if asked.on && !missing.is_empty() {
            let missing = missing.iter().map(|m| code(m)).collect::<Result<_, _>>()?;
            let refusal = ConfigError::FeatureDependency { missing };
            return Err(Fault::Stopped(refusal.into()));
        }
        let params = (
            &*asked.name,
            !asked.on,
            &*asked.by,
            asked.second.as_deref(),
            &*asked.reason,
        );
        let at = tx.optional::<Switch>(params).await?;
        let at = at.and_then(|(at,)| Instant::parse(&at).ok());
        let at = at.ok_or_else(|| Fault::Stopped(damaged(())))?;
        let name = code(&asked.name)?;
        let event = ConfigEvent::FeatureChanged(ConfigFeatureChanged {
            name: name.clone(),
            on: asked.on,
            emergency: true,
        });
        let subject = format!("feature:{}", at.unix_millis());
        kit_events::write(tx, subject, &event).await?;
        Ok(ConfigFeature {
            name,
            on: asked.on && features::on(&asked.name, &documents, pack, &self.today()),
            emergency_off: !asked.on,
            by: kit_ids::StaffId::parse(&asked.by).ok(),
            reason: Some(PersonalText::new(asked.reason.clone())),
            at: Some(at),
            change_id: None,
        })
    }

    pub(crate) async fn switch(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::SetFeature>,
        request: crate::SetFeatureRequest,
    ) -> Result<crate::SetFeatureResponse, Halt<ConfigError>> {
        let refused = |e: GeneralError| Halt::from(Refusal::from(e));
        if !admitted.holds("wallet.config.emergency") {
            return Err(refused(GeneralError::NotAllowed));
        }
        // Switching on again needs two persons; switching off never waits for anybody.
        if request.on {
            let two = [Approval::FourEyes, Approval::Reason];
            admitted.demand(&two).map_err(refused)?;
        }
        let signed = admitted.evidence().signed();
        let by = signed.map(kit_contract::Signed::staff);
        let by = by.ok_or_else(|| refused(GeneralError::NotAllowed))?;
        let second = signed.and_then(kit_contract::Signed::second);
        let second = second.filter(|_| request.on);
        if request.on && second.is_none() {
            return Err(refused(GeneralError::ApprovalRequired));
        }
        let asked = std::sync::Arc::new(Asked {
            name: request.name.as_str().to_owned(),
            on: request.on,
            by: by.to_string(),
            second: second.map(|s| s.to_string()),
            reason: read(&request.reason).to_owned(),
        });
        let done: Result<_, Fault> = ctx
            .transaction_boxed(Cause::operation("config.SetFeature"), move |tx| {
                let asked = asked.clone();
                Box::pin(async move { self.set(tx, &asked).await })
            })
            .await;
        halt(done).map(|feature| crate::SetFeatureResponse { feature })
    }
}
