// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Drafts, checks, stored versions and effective values.

use std::sync::Arc;
use std::time::Duration;

use kit_class::Purpose;
use kit_contract::{Admitted, Code, Declared, Hash, PersonalText, Refusal, Token};
use kit_db::{DbError, RowId, Tx};
use kit_errors::GeneralError;
use kit_ids::{Clock, ConfigVersionId, Random, StaffId};
use serde_json::Value;

use crate::checks::{self, Documents, Finding};
use crate::queries::{
    AddVersion, InForce, MarkChecked, Members, NewRelease, Newest, Release, TouchRelease, Version,
};
use crate::reader::Reader;
use crate::schema::SCHEMA_VERSION;
use crate::values::{Level, Setting};
use crate::{ConfigCheckOutcome, ConfigCheckResult, ConfigLevel, ConfigState, op};
use crate::{ConfigError, base64, json, secret};

/// Titles and reasons are read to be stored and shown to staff.
struct Keeping;

impl Purpose for Keeping {
    fn name(&self) -> &'static str {
        "configuration_record"
    }
}

fn read(text: &PersonalText) -> &str {
    text.reveal_for(&Keeping)
}

/// Why an operation did not answer.
pub(crate) type Stop = Refusal<ConfigError>;

/// A version as the interface shows it, with its content.
type Versioned = (crate::ConfigVersion, crate::ConfigDocument);

type VersionRow = <Version as kit_db::Query>::Row;

/// The module, with the snapshot of its program.
pub struct Configuration {
    pub(crate) reader: Arc<Reader>,
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) random: Arc<dyn Random>,
}

impl Configuration {
    /// The module over a loaded snapshot.
    #[must_use]
    pub fn new(reader: Arc<Reader>, clock: Arc<dyn Clock>, random: Arc<dyn Random>) -> Self {
        Self {
            reader,
            clock,
            random,
        }
    }

    /// The day of the clock, `YYYY-MM-DD`.
    pub(crate) fn today(&self) -> String {
        self.clock.now().to_string().chars().take(10).collect()
    }
}

pub(crate) fn database(_: DbError) -> Stop {
    let after = Duration::from_secs(1);
    GeneralError::DependencyUnavailable { after }.into()
}

/// A stored value that does not have the form that this program writes.
pub(crate) fn damaged<E>(_: E) -> Stop {
    GeneralError::StoppedForSafety.into()
}

/// A code for a path or a value; `document` where the text cannot be one.
pub(crate) fn code(text: &str) -> Result<Code, Stop> {
    let grouped = if text.bytes().all(|b| b.is_ascii_digit()) {
        let digits: Vec<_> = text.chars().rev().collect();
        let groups: Vec<String> = digits.chunks(3).map(|c| c.iter().collect()).collect();
        groups.join("_").chars().rev().collect()
    } else {
        text.to_owned()
    };
    Code::parse(&grouped)
        .or_else(|_| Code::parse("document"))
        .map_err(damaged)
}

fn invalid(path: &str) -> Stop {
    match code(path) {
        Ok(path) => ConfigError::DocumentInvalid { path }.into(),
        Err(stop) => stop,
    }
}

pub(crate) fn row(id: ConfigVersionId) -> RowId {
    RowId::new(id.to_bytes())
}

pub(crate) fn id(row: RowId) -> Result<ConfigVersionId, Stop> {
    ConfigVersionId::from_bytes(*row.as_bytes()).map_err(damaged)
}

pub(crate) fn state(word: &str) -> Result<ConfigState, Stop> {
    Ok(match word {
        "draft" => ConfigState::Draft,
        "checked" => ConfigState::Checked,
        "approved" => ConfigState::Approved,
        "scheduled" => ConfigState::Scheduled,
        "active" => ConfigState::Active,
        "replaced" => ConfigState::Replaced,
        "withdrawn" => ConfigState::Withdrawn,
        other => return Err(damaged(other)),
    })
}

pub(crate) fn etag(number: i64) -> Result<Token, Stop> {
    Token::parse(&format!("v{number}")).map_err(damaged)
}

fn etag_number(token: &Token) -> Result<i64, Stop> {
    let number = token
        .as_str()
        .strip_prefix('v')
        .and_then(|n| n.parse().ok());
    number.ok_or_else(|| GeneralError::ChangedMeanwhile.into())
}

fn author<O: Declared>(admitted: &Admitted<O>) -> Result<StaffId, Stop> {
    let id = admitted.principal().staff_id();
    id.ok_or_else(|| GeneralError::NotAllowed.into())
}

/// The documents of the newest snapshot, read in the transaction.
async fn in_force(tx: &mut Tx<'_>) -> Result<Documents, Stop> {
    let newest = tx.optional::<Newest>(()).await.map_err(database)?;
    let number = newest.map_or(0, |(n,)| n);
    let rows = tx.all::<InForce>((number,)).await.map_err(database)?;
    let mut all = Documents::new();
    for (kind, name, _, content, _, _) in rows {
        let value = json::parse(&content).ok_or_else(|| damaged(()))?;
        all.insert((kind, name), value);
    }
    Ok(all)
}

/// A document that may be stored: strict, without secrets, of a known kind and schema.
fn accept(request: &crate::PutDraftRequest) -> Result<Value, Stop> {
    let bytes = base64::decode(request.content.as_str()).ok_or_else(|| invalid("document"))?;
    let value = json::parse(&bytes).ok_or_else(|| invalid("document"))?;
    let reason = Value::from(read(&request.reason));
    let title = request.title.as_ref().map(|t| Value::from(read(t)));
    let secret = [Some(&value), Some(&reason), title.as_ref()]
        .into_iter()
        .flatten()
        .any(secret::holds_secret);
    if secret {
        return Err(ConfigError::SecretInDocument.into());
    }
    if request.schema_version != SCHEMA_VERSION {
        return Err(invalid("schema_version"));
    }
    if !json::is_name(request.name.as_str()) {
        return Err(invalid("name"));
    }
    let mut found = Vec::new();
    checks::shape(
        request.kind.as_str(),
        request.name.as_str(),
        &value,
        &mut found,
    );
    match found.first() {
        Some(finding) => Err(invalid(&finding.place)),
        None => Ok(value),
    }
}

impl Configuration {
    /// Refuses a value that is unknown, out of range or less strict than a higher level.
    fn judge(
        &self,
        request: &crate::PutDraftRequest,
        value: &Value,
        mut all: Documents,
    ) -> Result<(), Stop> {
        let own = (
            request.kind.as_str().to_owned(),
            request.name.as_str().to_owned(),
        );
        all.insert(own.clone(), value.clone());
        let mut found = Vec::new();
        let broken = checks::bounds(&self.today(), self.reader.pack(), &all, &mut found);
        if let Some(one) = broken
            .iter()
            .find(|b| (&b.place.0, &b.place.1) == (&own.0, &own.1))
        {
            let text = |s: &Setting| code(s.json().to_string().trim_matches('"'));
            let (value, bound) = (text(&one.value)?, text(&one.bound)?);
            return Err(ConfigError::BoundViolated { value, bound }.into());
        }
        let prefix = format!("{}.{}.values.", own.0, own.1);
        let mine = |f: &&Finding| f.failed && f.place.starts_with(&prefix);
        match found.iter().find(mine) {
            Some(f) if f.code == "unknown_key" => Err(ConfigError::UnknownKey.into()),
            Some(f) => Err(invalid(&f.place)),
            None => Ok(()),
        }
    }

    /// The release that takes the draft: a new one, or one that may still change.
    async fn release_for(
        &self,
        tx: &mut Tx<'_>,
        request: &crate::PutDraftRequest,
        by: &str,
    ) -> Result<RowId, Stop> {
        let release = match (request.release_id, request.version_id) {
            (Some(release), _) => Some(row(release)),
            (None, Some(version)) => {
                let found = tx
                    .optional::<Version>((row(version),))
                    .await
                    .map_err(database)?;
                Some(found.ok_or(GeneralError::NotFound)?.0)
            }
            (None, None) => None,
        };
        if let Some(release) = release {
            let Some(token) = &request.etag else {
                return Err(GeneralError::ChangedMeanwhile.into());
            };
            let expected = Some(etag_number(token)?);
            let touched = tx.optional::<TouchRelease>((release, expected)).await;
            return match touched.map_err(database)? {
                Some(_) => Ok(release),
                None => Err(GeneralError::ChangedMeanwhile.into()),
            };
        }
        let release = row(ConfigVersionId::new(
            self.clock.as_ref(),
            self.random.as_ref(),
        ));
        let title = request.title.as_ref().map_or("", read);
        tx.run::<NewRelease>((release, title, read(&request.reason), by))
            .await
            .map_err(database)?;
        Ok(release)
    }

    pub(crate) async fn draft(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::PutDraft>,
        request: crate::PutDraftRequest,
    ) -> Result<crate::PutDraftResponse, Stop> {
        let by = author(admitted)?.to_string();
        let value = accept(&request)?;
        let all = in_force(tx).await?;
        self.judge(&request, &value, all)?;
        let release = self.release_for(tx, &request, &by).await?;
        let version = ConfigVersionId::new(self.clock.as_ref(), self.random.as_ref());
        let content = json::canonical(&value);
        let schema = i32::try_from(request.schema_version).map_err(damaged)?;
        tx.run::<AddVersion>((
            row(version),
            release,
            request.kind.as_str(),
            request.name.as_str(),
            schema,
            content.as_bytes(),
            request.base_version.map(row),
            &by,
            read(&request.reason),
        ))
        .await
        .map_err(database)?;
        Ok(crate::PutDraftResponse {
            version: self.version_of(tx, row(version)).await?.0,
            release: self.release_of(tx, release).await?,
        })
    }

    pub(crate) async fn version_of(
        &self,
        tx: &mut Tx<'_>,
        version: RowId,
    ) -> Result<Versioned, Stop> {
        let found = tx.optional::<Version>((version,)).await.map_err(database)?;
        self.versioned(version, found.ok_or(GeneralError::NotFound)?)
    }

    pub(crate) fn versioned(&self, version: RowId, found: VersionRow) -> Result<Versioned, Stop> {
        let (release, kind, name, number, schema, content, hash, base, by, reason, word, tag) =
            found;
        let kind = code(&kind)?;
        let name = code(&name)?;
        let number = u64::try_from(number).map_err(damaged)?;
        let schema_version = u32::try_from(schema).map_err(damaged)?;
        let content_hash = Hash::parse(&hash).map_err(damaged)?;
        let document = crate::ConfigDocument {
            version_id: id(version)?,
            kind: kind.clone(),
            name: name.clone(),
            number,
            schema_version,
            content: base64::encode(&content)?,
            content_hash: content_hash.clone(),
        };
        let version = crate::ConfigVersion {
            id: id(version)?,
            kind,
            name,
            number,
            schema_version,
            content_hash,
            base_version: base.map(id).transpose()?,
            state: state(&word)?,
            release_id: Some(id(release)?),
            country_pack_version: code(&self.reader.pack().version)?,
            check_results: Vec::new(),
            created_by: StaffId::parse(&by).map_err(damaged)?,
            effective_at: None,
            activated_at: None,
            replaced_at: None,
            reason: PersonalText::new(reason),
            etag: etag(tag)?,
        };
        Ok((version, document))
    }

    pub(crate) async fn release_of(
        &self,
        tx: &mut Tx<'_>,
        release: RowId,
    ) -> Result<crate::ConfigRelease, Stop> {
        let found = tx.optional::<Release>((release,)).await.map_err(database)?;
        let (title, reason, word, tag, snapshot, members) = found.ok_or(GeneralError::NotFound)?;
        let version_ids = members
            .iter()
            .map(|uuid| {
                let row = uuid_row(uuid).ok_or_else(|| damaged(()))?;
                id(row)
            })
            .collect::<Result<_, _>>()?;
        Ok(crate::ConfigRelease {
            id: id(release)?,
            title: PersonalText::new(title),
            reason: PersonalText::new(reason),
            version_ids,
            state: state(&word)?,
            // Not computed before releases are built; loosening is the careful answer (CFG-048).
            effect: crate::ConfigEffect::Loosens,
            change_id: None,
            signatures: Vec::new(),
            effective_at: None,
            snapshot_number: snapshot.map(u64::try_from).transpose().map_err(damaged)?,
            package_hash: None,
            source_environment: None,
            etag: etag(tag)?,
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
        let before = in_force(tx).await?;
        let mut after = before.clone();
        let members = tx.all::<Members>((release,)).await.map_err(database)?;
        let mut drafts = Vec::new();
        for (kind, name, _, content, _, _) in members {
            let value = json::parse(&content).ok_or_else(|| damaged(()))?;
            after.insert((kind.clone(), name.clone()), value);
            drafts.push((kind, name));
        }
        let (found, _) = checks::all_of(&self.today(), self.reader.pack(), &after);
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

    pub(crate) fn value(
        &self,
        request: &crate::GetEffectiveRequest,
    ) -> Result<crate::GetEffectiveResponse, Stop> {
        // Values of single customers are not stored yet.
        if request.party_id.is_some() {
            return Err(GeneralError::FeatureDisabled.into());
        }
        let key = request.key.as_str();
        let (rule, _) = crate::values::rule(key).ok_or(ConfigError::UnknownKey)?;
        let product = request.product_code.as_ref().map(Code::as_str);
        let snapshot = self.reader.snapshot();
        let day = self.today();
        let found = checks::effective(key, product, &day, self.reader.pack(), &snapshot.documents)
            .ok_or(GeneralError::NotFound)?;
        let version = |kind: &str, name: Option<&str>| {
            let of = |(k, n): &(String, String)| k == kind && name.is_none_or(|name| name == n);
            snapshot
                .versions
                .iter()
                .find(|(key, _)| of(key))
                .map(|(_, v)| id(v.id))
        };
        let version_id = match found.origin {
            Level::Country => None,
            Level::Institution => version("institution", None),
            Level::Product => version("products", product),
        };
        let source = self
            .reader
            .pack()
            .on(key, &day)
            .and_then(|v| crate::preview::source(&v.source));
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

/// The row of a UUID in its text form.
fn uuid_row(text: &str) -> Option<RowId> {
    let digits: String = text.chars().filter(|c| *c != '-').collect();
    let number = u128::from_str_radix(&digits, 16).ok()?;
    (digits.len() == 32).then(|| RowId::new(number.to_be_bytes()))
}

const fn level(level: Level) -> ConfigLevel {
    match level {
        Level::Country => ConfigLevel::Country,
        Level::Institution => ConfigLevel::Institution,
        Level::Product => ConfigLevel::Product,
    }
}

fn result(finding: &Finding) -> Result<ConfigCheckResult, Stop> {
    let outcome = if finding.failed {
        ConfigCheckOutcome::Failed
    } else {
        ConfigCheckOutcome::Warning
    };
    Ok(ConfigCheckResult {
        code: code(finding.code)?,
        outcome,
        path: Some(code(&finding.place)?),
    })
}
