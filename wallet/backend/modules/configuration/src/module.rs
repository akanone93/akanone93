// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Drafts, checks, stored versions and effective values.

use std::sync::Arc;
use std::time::Duration;

use kit_class::Purpose;
use kit_contract::{Admitted, Code, Declared, Hash, PersonalText, Refusal, Token};
use kit_db::{DbError, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::Boundaries;
use kit_ids::{Clock, ConfigVersionId, Random, StaffId};
use serde_json::Value;

use crate::checks::{self, Documents, Finding};
use crate::institution::{Reports, Unreported};
use crate::pack::{self, PackChange};
use crate::queries::{
    AddVersion, InForce, NewRelease, Newest, Origin, Release, Signatures, TouchRelease, Version,
};
use crate::reader::Reader;
use crate::schema::SCHEMA_VERSION;
use crate::sign::Changes;
use crate::values::PersonValues;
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

pub(crate) fn read(text: &PersonalText) -> &str {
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
    pub(crate) changes: Arc<dyn Changes>,
    pub(crate) reports: Arc<dyn Reports>,
    pub(crate) persons: Option<Arc<dyn PersonValues>>,
    pub(crate) owners: Vec<Arc<dyn crate::Owner>>,
    pub(crate) unusable: crate::Unusable,
    pub(crate) boundaries: Boundaries,
}

impl Configuration {
    /// Hands the module boundaries that tell a test of each step (`VER-050`).
    #[must_use]
    pub fn watched_by(mut self, boundaries: Boundaries) -> Self {
        self.boundaries = boundaries;
        self
    }

    /// The module over a loaded snapshot.
    #[must_use]
    pub fn new(
        reader: Arc<Reader>,
        clock: Arc<dyn Clock>,
        random: Arc<dyn Random>,
        changes: Arc<dyn Changes>,
    ) -> Self {
        Self {
            reader,
            clock,
            random,
            changes,
            reports: Arc::new(Unreported),
            persons: None,
            owners: Vec::new(),
            unusable: |_| Vec::new(),
            boundaries: Boundaries::default(),
        }
    }

    /// Where the values come from that a customer chose for himself. Without them a question
    /// about one person is refused.
    #[must_use]
    pub fn with_persons(mut self, persons: Arc<dyn PersonValues>) -> Self {
        self.persons = Some(persons);
        self
    }

    /// What the newer country pack of this program changes against the one before it, with
    /// the date of each change and the documents whose value it no longer allows (CFG-062).
    #[must_use]
    pub fn pack_changes(&self) -> Vec<PackChange> {
        let Some((previous, newer)) = self.reader.packs() else {
            return Vec::new();
        };
        let snapshot = self.reader.snapshot();
        pack::changes(previous, newer, &snapshot.documents, &self.today())
    }

    /// Lists the differences of a newer pack among the findings, to be looked at.
    pub(crate) fn pack_differences(&self, found: &mut Vec<Finding>) {
        for change in self.pack_changes() {
            found.push(Finding {
                code: "pack_differs",
                failed: false,
                place: change.key.clone(),
            });
            for document in &change.not_allowed {
                found.push(Finding {
                    code: "pack_disallows",
                    failed: false,
                    place: format!("{document}.values.{}", change.key),
                });
            }
        }
    }

    /// Where the items of the checklist come from that other parts work out.
    #[must_use]
    pub fn with_reports(mut self, reports: Arc<dyn Reports>) -> Self {
        self.reports = reports;
        self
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

pub(crate) const fn word(state: ConfigState) -> &'static str {
    match state {
        ConfigState::Draft => "draft",
        ConfigState::Checked => "checked",
        ConfigState::Approved => "approved",
        ConfigState::Scheduled => "scheduled",
        ConfigState::Active => "active",
        ConfigState::Replaced => "replaced",
        ConfigState::Withdrawn => "withdrawn",
    }
}

pub(crate) fn etag(number: i64) -> Result<Token, Stop> {
    Token::parse(&format!("v{number}")).map_err(damaged)
}

pub(crate) fn etag_number(token: &Token) -> Result<i64, Stop> {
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
pub(crate) async fn in_force(tx: &mut Tx<'_>) -> Result<Documents, Stop> {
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
fn accept(request: &crate::PutDraftRequest, owned: bool) -> Result<Value, Stop> {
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
    let (kind, name) = (request.kind.as_str(), request.name.as_str());
    admit(kind, name, &value, owned)?;
    Ok(value)
}

/// A name and a document of a known kind that fits its schema and holds no secret. A kind that
/// an owner claims is an object that the owner checks before it can become `checked`.
pub(crate) fn admit(kind: &str, name: &str, value: &Value, owned: bool) -> Result<(), Stop> {
    if secret::holds_secret(value) {
        return Err(ConfigError::SecretInDocument.into());
    }
    if !json::is_name(name) {
        return Err(invalid("name"));
    }
    let mut found = Vec::new();
    if !(owned && value.is_object()) {
        checks::shape(kind, name, value, &mut found);
    }
    match found.first() {
        Some(finding) => Err(invalid(&finding.place)),
        None => Ok(()),
    }
}

type ReleaseRow = <Release as kit_db::Query>::Row;

/// A release as the interface shows it.
pub(crate) fn release(
    release: RowId,
    found: ReleaseRow,
    signatures: Vec<crate::ConfigSignature>,
) -> Result<crate::ConfigRelease, Stop> {
    let (title, reason, word, tag, snapshot, effect, change, at, members) = found;
    let version_ids = members
        .iter()
        .map(|uuid| id(uuid_row(uuid).ok_or_else(|| damaged(()))?))
        .collect::<Result<_, _>>()?;
    Ok(crate::ConfigRelease {
        id: id(release)?,
        title: PersonalText::new(title),
        reason: PersonalText::new(reason),
        version_ids,
        state: state(&word)?,
        // Until it is computed at submission, loosening is the careful answer (CFG-048).
        effect: crate::sign::effect_named(effect.as_deref()),
        change_id: change
            .map(|c| kit_ids::StaffChangeId::from_bytes(*c.as_bytes()).map_err(damaged))
            .transpose()?,
        signatures,
        effective_at: at
            .map(|at| kit_ids::Instant::parse(&at).map_err(damaged))
            .transpose()?,
        snapshot_number: snapshot.map(u64::try_from).transpose().map_err(damaged)?,
        package_hash: None,
        source_environment: None,
        etag: etag(tag)?,
    })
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
            // What was promoted is not edited (CFG-051).
            let origin = tx.optional::<Origin>((release,)).await.map_err(database)?;
            if origin.is_some_and(|(source, _, _)| source.is_some()) {
                return Err(ConfigError::VersionState.into());
            }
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
        let value = accept(&request, self.owned(request.kind.as_str()))?;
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
        wanted: RowId,
    ) -> Result<crate::ConfigRelease, Stop> {
        let found = tx.optional::<Release>((wanted,)).await.map_err(database)?;
        let ids = [wanted];
        let rows = tx.all::<Signatures>((&ids,)).await.map_err(database)?;
        let signatures = rows
            .into_iter()
            .map(|row| crate::snapshots::signature(row).map(|(_, s)| s))
            .collect::<Result<_, _>>()?;
        let mut shown = release(wanted, found.ok_or(GeneralError::NotFound)?, signatures)?;
        let origin = tx.optional::<Origin>((wanted,)).await.map_err(database)?;
        if let Some((source, package, _)) = origin {
            shown.source_environment = source.as_deref().map(code).transpose()?;
            let package = package.map(|h| Hash::parse(&h).map_err(damaged));
            shown.package_hash = package.transpose()?;
        }
        Ok(shown)
    }
}

/// The row of a UUID in its text form.
fn uuid_row(text: &str) -> Option<RowId> {
    let digits: String = text.chars().filter(|c| *c != '-').collect();
    let number = u128::from_str_radix(&digits, 16).ok()?;
    (digits.len() == 32).then(|| RowId::new(number.to_be_bytes()))
}

pub(crate) const fn level(level: Level) -> ConfigLevel {
    match level {
        Level::Country => ConfigLevel::Country,
        Level::Institution => ConfigLevel::Institution,
        Level::Product => ConfigLevel::Product,
        Level::Customer => ConfigLevel::Customer,
    }
}

pub(crate) fn result(finding: &Finding) -> Result<ConfigCheckResult, Stop> {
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
