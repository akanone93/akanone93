// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The checks of a release (CFG-030 to 035).

use std::time::Duration;

use kit_contract::Code;
use kit_db::{RowId, Tx};
use kit_errors::GeneralError;

use crate::checks::{self, Documents, Finding};
use crate::module::{Configuration, Stop, damaged, database, id, in_force, level, result, row};
use crate::queries::{Cell, MarkChecked, Members, TouchRelease, Untried};
use crate::values::{Level, Setting};
use crate::{ConfigError, base64, json};

/// The documents of a release over those in force, with what the checks find.
pub(crate) struct Assessed {
    pub(crate) before: Documents,
    pub(crate) after: Documents,
    pub(crate) drafts: Vec<(String, String)>,
    pub(crate) found: Vec<Finding>,
}

impl Configuration {
    /// All checks of a release as it would be in force, with the values of this cell.
    pub(crate) async fn assess(&self, tx: &mut Tx<'_>, release: RowId) -> Result<Assessed, Stop> {
        let before = in_force(tx).await?;
        let mut after = before.clone();
        let members = tx.all::<Members>((release,)).await.map_err(database)?;
        let mut drafts = Vec::new();
        for (kind, name, _, content, _, _) in members {
            let value = json::parse(&content).ok_or_else(|| damaged(()))?;
            after.insert((kind.clone(), name.clone()), value);
            drafts.push((kind, name));
        }
        let (mut found, _) = checks::all_of(&self.today(), self.reader.pack(), &after);
        let cell = tx.optional::<Cell>(()).await.map_err(database)?;
        // A cell that is not named is treated as the strictest one.
        if cell.is_none_or(|(environment,)| environment != "test") {
            checks::live(&self.today(), self.reader.pack(), &mut found);
        }
        self.ask_owners(tx, release, &before, &after, &mut found)
            .await?;
        self.leave_to_owners(&after, &mut found);
        self.try_readers(&after, &mut found);
        let untried = tx.all::<Untried>((release,)).await.map_err(database)?;
        checks::untried(&untried, &mut found);
        self.pack_differences(&mut found);
        Ok(Assessed {
            before,
            after,
            drafts,
            found,
        })
    }

    pub(crate) async fn check(
        &self,
        tx: &mut Tx<'_>,
        request: crate::ValidateRequest,
    ) -> Result<crate::ValidateResponse, Stop> {
        let release = row(request.release_id);
        // Returning the release to draft locks it, so that nothing joins it during the checks.
        let touched = tx
            .optional::<TouchRelease>((release, None))
            .await
            .map_err(database)?;
        if touched.is_none() {
            self.release_of(tx, release).await?;
            return Err(ConfigError::VersionState.into());
        }
        let Assessed {
            before,
            after,
            drafts,
            found,
        } = self.assess(tx, release).await?;
        if !found.iter().any(|f| f.failed) {
            tx.optional::<MarkChecked>((release,))
                .await
                .map_err(database)?;
        }
        let preview = crate::preview::of(&before, &after, &drafts)?;
        Ok(crate::ValidateResponse {
            release: self.release_of(tx, release).await?,
            findings: found.iter().map(result).collect::<Result<_, _>>()?,
            changes: preview.changes,
            products: preview.products,
            roles: Vec::new(),
            affected_persons: None,
            text_keys: preview.texts,
        })
    }

    /// What one person has chosen for a key that a customer may set; nothing where the key
    /// has no customer level or the person chose nothing.
    async fn chosen(&self, request: &crate::GetEffectiveRequest) -> Result<Option<Setting>, Stop> {
        let Some(party) = request.party_id else {
            return Ok(None);
        };
        // Without the owners of the values nothing is known of a person.
        let persons = self.persons.as_ref().ok_or(GeneralError::FeatureDisabled)?;
        let key = request.key.as_str();
        let (rule, customer) = crate::values::rule(key).ok_or(ConfigError::UnknownKey)?;
        if !customer {
            return Ok(None);
        }
        let product = request.product_code.as_ref().map(Code::as_str);
        let value = persons.value(party, key, product).await.map_err(|_| {
            let after = Duration::from_secs(1);
            GeneralError::DependencyUnavailable { after }
        })?;
        value
            .map(|v| Setting::read(rule, &v).ok_or_else(|| damaged(())))
            .transpose()
    }

    pub(crate) async fn value(
        &self,
        request: &crate::GetEffectiveRequest,
    ) -> Result<crate::GetEffectiveResponse, Stop> {
        let chosen = self.chosen(request).await?;
        let key = request.key.as_str();
        let (rule, _) = crate::values::rule(key).ok_or(ConfigError::UnknownKey)?;
        let product = request.product_code.as_ref().map(Code::as_str);
        let snapshot = self.reader.snapshot();
        let day = self.today();
        let found = checks::effective(key, product, &day, self.reader.pack(), &snapshot.documents)
            .ok_or(GeneralError::NotFound)?;
        let found = match chosen {
            // The customer only narrows what the levels above allow (CFG-020, 021).
            Some(own) => {
                let above = [(found.origin, found.value.clone()), (Level::Customer, own)];
                let narrowed = crate::values::resolve(rule, above).ok_or_else(|| damaged(()))?;
                let mut bounds = found.bounds;
                bounds.extend(narrowed.bounds.into_iter().skip(1));
                crate::values::Effective { bounds, ..narrowed }
            }
            None => found,
        };
        let version = |kind: &str, name: Option<&str>| {
            let of = |(k, n): &(String, String)| k == kind && name.is_none_or(|name| name == n);
            snapshot
                .versions
                .iter()
                .find(|(key, _)| of(key))
                .map(|(_, v)| id(v.id))
        };
        let version_id = match found.origin {
            Level::Country | Level::Customer => None,
            Level::Institution => version("institution", None),
            Level::Product => version("products", product),
        };
        // The pack that decided is named, which may be the base (CFG-066).
        let pack = self.reader.pack();
        let source = pack
            .on(key, &day)
            .zip(pack.holder(key, &day))
            .and_then(|(v, holder)| crate::preview::source(holder, &v.source));
        Ok(crate::GetEffectiveResponse {
            key: request.key.clone(),
            value: base64::encode(found.value.json().to_string().as_bytes())?,
            origin: level(found.origin),
            version_id: version_id.transpose()?,
            bounds: found
                .bounds
                .iter()
                .map(|(at, bound)| crate::preview::bound(level(*at), bound, rule))
                .collect::<Result<_, _>>()?,
            source,
        })
    }
}
