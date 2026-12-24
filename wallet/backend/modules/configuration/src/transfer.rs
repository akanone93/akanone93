// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Export, import, comparison, promotion and going back (CFG-050 to 055). Every release that
//! comes in this way takes the same checks and signatures as any other.

use std::collections::{BTreeMap, BTreeSet};

use kit_contract::{Admitted, Declared, Halt, Hash, Refusal, Token, Wire};
use kit_db::{Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_ids::ConfigVersionId;
use serde_json::Value;

use crate::activate::{halt, hold};
use crate::checks::{Documents, Finding};
use crate::life::Fault;
use crate::module::{Configuration, Stop, code, damaged, database, id, in_force, read, row};
use crate::package::{self, Package};
use crate::queries::{
    AddTrial, AddVersion, InForce, Intent, MarkChecked, Newest, Origin, Release, SetOrigin, Trials,
};
use crate::{ConfigDifference, ConfigDifferenceSide, ConfigError, ConfigFile, base64, json, op};

/// The key of a request that makes a release, with what was asked.
#[derive(Clone)]
pub(crate) struct Keyed {
    intent: String,
    hash: String,
}

impl Keyed {
    fn of<O: Declared>(admitted: &Admitted<O>, request: &O::Request) -> Result<Self, Stop> {
        let scope = admitted.scope().ok_or_else(|| damaged(()))?;
        Ok(Self {
            intent: format!("{} {} {}", scope.principal, scope.operation, scope.key),
            hash: crate::sign::hash_hex(request.write().to_string().as_bytes()),
        })
    }

    /// The release that this key has made already.
    async fn made(&self, tx: &mut Tx<'_>) -> Result<Option<RowId>, Fault> {
        match tx.optional::<Intent>((&*self.intent,)).await? {
            None => Ok(None),
            Some((release, hash)) if hash == self.hash => Ok(Some(release)),
            Some(_) => Err(Fault::Stopped(GeneralError::KeyReused.into())),
        }
    }
}

/// Where a new release came from.
#[derive(Default)]
struct Origin_<'a> {
    source: Option<&'a str>,
    package: Option<&'a str>,
    rollback: bool,
}

/// One document that joins a new release.
struct Joining {
    kind: String,
    name: String,
    schema: i32,
    content: Vec<u8>,
    author: String,
}

/// The refusal of what the checks found.
fn refusal(found: &[Finding]) -> Result<Option<Stop>, Stop> {
    let failed = || found.iter().filter(|f| f.failed);
    let Some(first) = failed().next() else {
        return Ok(None);
    };
    if let Some(bound) = failed().find(|f| f.code == "bound") {
        let value = code(&bound.place)?;
        let refused = ConfigError::BoundViolated {
            value: value.clone(),
            bound: value,
        };
        return Ok(Some(refused.into()));
    }
    let unverified = failed().filter(|f| f.code == "unverified");
    let keys = unverified
        .map(|f| code(&f.place))
        .collect::<Result<Vec<_>, _>>()?;
    if !keys.is_empty() {
        return Ok(Some(ConfigError::ValueUnverified { keys }.into()));
    }
    let path = code(&first.place)?;
    Ok(Some(ConfigError::DocumentInvalid { path }.into()))
}

fn parts(path: &str) -> Result<(&str, &str), Stop> {
    path.split_once('.')
        .filter(|(kind, name)| json::is_name(kind) && json::is_name(name))
        .ok_or_else(|| ConfigError::PackageInvalid.into())
}

/// The documents of files, each once and each strict JSON.
fn documents_of(files: &[ConfigFile]) -> Result<Documents, Stop> {
    let mut all = Documents::new();
    for file in files {
        let path = file.path.as_str();
        let (kind, name) = parts(path)?;
        let invalid = || -> Stop {
            code(path).map_or_else(
                |stop| stop,
                |path| ConfigError::DocumentInvalid { path }.into(),
            )
        };
        let bytes = base64::decode(file.content.as_str()).ok_or_else(invalid)?;
        let value = json::parse(&bytes).ok_or_else(invalid)?;
        if all
            .insert((kind.to_owned(), name.to_owned()), value)
            .is_some()
        {
            return Err(invalid());
        }
    }
    Ok(all)
}

/// The version of each document in force.
async fn bases(
    tx: &mut Tx<'_>,
    number: i64,
) -> Result<BTreeMap<(String, String), (Vec<u8>, i64, RowId)>, Fault> {
    let rows = tx.all::<InForce>((number,)).await?;
    Ok(rows
        .into_iter()
        .map(|(kind, name, number, content, _, version)| ((kind, name), (content, number, version)))
        .collect())
}

fn member_paths(old: &Value, new: &Value) -> Result<Vec<kit_contract::Code>, Stop> {
    let empty = serde_json::Map::new();
    let (old, new) = (
        old.as_object().unwrap_or(&empty),
        new.as_object().unwrap_or(&empty),
    );
    let names: BTreeSet<&String> = old.keys().chain(new.keys()).collect();
    names
        .into_iter()
        .filter(|n| old.get(n.as_str()) != new.get(n.as_str()))
        .map(|n| code(n))
        .collect()
}

fn difference(
    key: &(String, String),
    side: ConfigDifferenceSide,
    paths: Vec<kit_contract::Code>,
) -> Result<ConfigDifference, Stop> {
    Ok(ConfigDifference {
        kind: code(&key.0)?,
        name: code(&key.1)?,
        side,
        paths,
    })
}

impl Configuration {
    pub(crate) async fn compare(
        &self,
        ctx: &mut Context,
        request: crate::CompareFilesRequest,
    ) -> Result<crate::CompareFilesResponse, Stop> {
        let given = documents_of(&request.files)?;
        let (number, rows) = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let number = rx.optional::<Newest>(()).await?.map_or(0, |(n,)| n);
                    let rows = rx.all::<InForce>((number,)).await?;
                    Ok::<_, kit_db::DbError>((number, rows))
                })
            })
            .await
            .map_err(database)?;
        let mut active = Documents::new();
        for (kind, name, _, content, _, _) in rows {
            let value = json::parse(&content).ok_or_else(|| damaged(()))?;
            active.insert((kind, name), value);
        }
        let mut differences = Vec::new();
        for (key, new) in &given {
            match active.get(key) {
                None => differences.push(difference(
                    key,
                    ConfigDifferenceSide::OnlyInFiles,
                    Vec::new(),
                )?),
                Some(old) if old != new => {
                    let paths = member_paths(old, new)?;
                    differences.push(difference(key, ConfigDifferenceSide::Changed, paths)?);
                }
                Some(_) => {}
            }
        }
        for key in active.keys().filter(|k| !given.contains_key(*k)) {
            differences.push(difference(
                key,
                ConfigDifferenceSide::OnlyActive,
                Vec::new(),
            )?);
        }
        Ok(crate::CompareFilesResponse {
            snapshot_number: u64::try_from(number).map_err(damaged)?,
            differences,
        })
    }

    /// The files of a release or of the snapshot in force; for an active release of `test`
    /// also its package.
    async fn files(
        &self,
        tx: &mut Tx<'_>,
        request: &crate::ExportRequest,
    ) -> Result<crate::ExportResponse, Fault> {
        let mut found: Vec<(String, String, Vec<u8>)> = Vec::new();
        let mut package = None;
        if let Some(wanted) = request.release_id {
            let release = crate::signing::stored(tx, row(wanted)).await?;
            let active =
                self.release_of(tx, row(wanted)).await?.state == crate::ConfigState::Active;
            let whole = request.kinds.is_empty();
            if active && whole && self.reader.trust().cell().environment == "test" {
                let trials = tx.all::<Trials>((row(wanted),)).await?;
                let bytes = package::write(&release, &wanted.to_string(), &trials);
                package = Some(bytes.ok_or_else(|| Fault::Stopped(damaged(())))?);
            }
            found.extend(
                release
                    .members
                    .into_iter()
                    .map(|m| (m.kind, m.name, m.content)),
            );
        } else {
            let newest = tx.optional::<Newest>(()).await?.map_or(0, |(n,)| n);
            let rows = bases(tx, newest).await?.into_iter();
            found.extend(rows.map(|((kind, name), (content, _, _))| (kind, name, content)));
        }
        let wanted = |kind: &str| {
            request.kinds.is_empty() || request.kinds.iter().any(|k| k.as_str() == kind)
        };
        let files = found
            .into_iter()
            .filter(|(kind, _, _)| wanted(kind))
            .map(|(kind, name, content)| {
                Ok(ConfigFile {
                    path: code(&format!("{kind}.{name}"))?,
                    content: base64::encode(&content)?,
                })
            })
            .collect::<Result<_, Stop>>()?;
        let hash = package.as_deref().map(crate::sign::hash_hex);
        Ok(crate::ExportResponse {
            files,
            package: package.as_deref().map(base64::encode).transpose()?,
            package_hash: hash.map(|h| Hash::parse(&h).map_err(damaged)).transpose()?,
        })
    }

    pub(crate) async fn export_files(
        &self,
        ctx: &mut Context,
        request: crate::ExportRequest,
    ) -> Result<crate::ExportResponse, Stop> {
        let request = std::sync::Arc::new(request);
        // A transaction, not a read, so that the files are those of one moment.
        let done: Result<_, Fault> = ctx
            .transaction_boxed(Cause::operation("config.Export"), move |tx| {
                let request = request.clone();
                Box::pin(async move { self.files(tx, &request).await })
            })
            .await;
        match done {
            Ok(files) => Ok(files),
            Err(Fault::Stopped(stop)) => Err(stop),
            Err(Fault::Database(error)) => Err(database(error)),
        }
    }

    /// A new draft release with these documents, each based on the version in force.
    async fn open(
        &self,
        tx: &mut Tx<'_>,
        by: &str,
        reason: &str,
        keyed: &Keyed,
        from: Origin_<'_>,
        documents: Vec<Joining>,
    ) -> Result<RowId, Fault> {
        let fresh = || {
            row(ConfigVersionId::new(
                self.clock.as_ref(),
                self.random.as_ref(),
            ))
        };
        let release = fresh();
        tx.run::<crate::queries::NewRelease>((release, "", reason, by))
            .await?;
        let newest = tx.optional::<Newest>(()).await?.map_or(0, |(n,)| n);
        let bases = bases(tx, newest).await?;
        for one in documents {
            let base = bases
                .get(&(one.kind.clone(), one.name.clone()))
                .map(|(_, _, version)| *version);
            tx.run::<AddVersion>((
                fresh(),
                release,
                &one.kind,
                &one.name,
                one.schema,
                &one.content,
                base,
                &one.author,
                reason,
            ))
            .await?;
        }
        let origin = (
            release,
            &*keyed.intent,
            &*keyed.hash,
            from.source,
            from.package,
            from.rollback,
        );
        tx.optional::<SetOrigin>(origin).await?;
        Ok(release)
    }

    /// Runs every check with the values of this cell and marks the release as checked.
    async fn checked(&self, tx: &mut Tx<'_>, release: RowId) -> Result<(), Fault> {
        let assessed = self.assess(tx, release).await?;
        if let Some(stop) = refusal(&assessed.found)? {
            return Err(Fault::Stopped(stop));
        }
        tx.optional::<MarkChecked>((release,)).await?;
        Ok(())
    }

    async fn imported(
        &self,
        tx: &mut Tx<'_>,
        by: &str,
        keyed: &Keyed,
        reason: &str,
        files: &[ConfigFile],
    ) -> Result<crate::ImportResponse, Fault> {
        let release = if let Some(made) = keyed.made(tx).await? {
            made
        } else {
            let mut documents = Vec::new();
            let mut all = in_force(tx).await?;
            for ((kind, name), value) in documents_of(files)? {
                crate::module::admit(&kind, &name, &value)?;
                all.insert((kind.clone(), name.clone()), value.clone());
                documents.push(Joining {
                    kind,
                    name,
                    schema: i32::try_from(crate::schema::SCHEMA_VERSION).unwrap_or(1),
                    content: json::canonical(&value).into_bytes(),
                    author: by.to_owned(),
                });
            }
            self.open(tx, by, reason, keyed, Origin_::default(), documents)
                .await?
        };
        let shown = self.release_of(tx, release).await?;
        let mut versions = Vec::new();
        for version in &shown.version_ids {
            versions.push(self.version_of(tx, row(*version)).await?.0);
        }
        Ok(crate::ImportResponse {
            release: shown,
            versions,
        })
    }

    pub(crate) async fn import_files(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::Import>,
        request: crate::ImportRequest,
    ) -> Result<crate::ImportResponse, Stop> {
        let by = admitted
            .principal()
            .staff_id()
            .ok_or(GeneralError::NotAllowed)?;
        let keyed = Keyed::of(admitted, &request)?;
        let reason = read(&request.reason);
        if crate::secret::holds_secret(&Value::from(reason)) {
            return Err(ConfigError::SecretInDocument.into());
        }
        let done = self
            .imported(tx, &by.to_string(), &keyed, reason, &request.files)
            .await;
        done.map_err(|fault| match fault {
            Fault::Stopped(stop) => stop,
            Fault::Database(error) => database(error),
        })
    }

    async fn taken_in(
        &self,
        tx: &mut Tx<'_>,
        by: &str,
        keyed: &Keyed,
        reason: &str,
        package: &Package,
    ) -> Result<crate::ConfigRelease, Fault> {
        hold(tx).await?;
        if let Some(made) = keyed.made(tx).await? {
            return Ok(self.release_of(tx, made).await?);
        }
        let documents = package
            .members
            .iter()
            .map(|(m, schema)| Joining {
                kind: m.kind.clone(),
                name: m.name.clone(),
                schema: *schema,
                content: m.content.clone(),
                // Who wrote it in `test` cannot sign it in `live` either.
                author: m.author.clone(),
            })
            .collect();
        for (kind, hash, result) in &package.trials {
            tx.run::<AddTrial>((kind, hash, "trial", result)).await?;
        }
        let from = Origin_ {
            source: Some("test"),
            package: Some(&package.hash),
            rollback: false,
        };
        let release = self.open(tx, by, reason, keyed, from, documents).await?;
        self.checked(tx, release).await?;
        Ok(self.release_of(tx, release).await?)
    }

    pub(crate) async fn promote_package(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Promote>,
        request: crate::PromoteRequest,
    ) -> Result<crate::PromoteResponse, Halt<ConfigError>> {
        let by = admitted.principal().staff_id();
        let Some(by) = by.filter(|_| admitted.holds("wallet.config.activate")) else {
            return Err(Halt::from(Refusal::from(GeneralError::NotAllowed)));
        };
        let keyed = Keyed::of(admitted, &request).map_err(Halt::from)?;
        let invalid = || Halt::from(Stop::from(ConfigError::PackageInvalid));
        if self.reader.trust().cell().environment != "live" {
            return Err(invalid());
        }
        let bytes = base64::decode(request.package.as_str()).ok_or_else(invalid)?;
        let package = package::read(&bytes, self.reader.trust()).ok_or_else(invalid)?;
        let shared = std::sync::Arc::new((
            by.to_string(),
            keyed,
            read(&request.reason).to_owned(),
            package,
        ));
        let done: Result<_, Fault> = ctx
            .transaction_boxed(Cause::operation("config.Promote"), move |tx| {
                let shared = shared.clone();
                Box::pin(async move {
                    let (by, keyed, reason, package) = &*shared;
                    self.taken_in(tx, by, keyed, reason, package).await
                })
            })
            .await;
        halt(done).map(|release| crate::PromoteResponse { release })
    }

    async fn gone_back(
        &self,
        tx: &mut Tx<'_>,
        by: &str,
        keyed: &Keyed,
        reason: &str,
        earlier: RowId,
    ) -> Result<RowId, Fault> {
        hold(tx).await?;
        if let Some(made) = keyed.made(tx).await? {
            return Ok(made);
        }
        let found = tx.optional::<Release>((earlier,)).await?;
        let found = found.ok_or_else(|| Fault::Stopped(GeneralError::NotFound.into()))?;
        let Some(number) = found.4 else {
            return Err(Fault::Stopped(ConfigError::VersionState.into()));
        };
        let newest = tx.optional::<Newest>(()).await?.map_or(0, |(n,)| n);
        let now = bases(tx, newest).await?;
        let documents: Vec<_> = bases(tx, number)
            .await?
            .into_iter()
            .filter(|(key, (content, _, _))| now.get(key).is_none_or(|(c, _, _)| c != content))
            .map(|((kind, name), (content, _, _))| Joining {
                kind,
                name,
                schema: i32::try_from(crate::schema::SCHEMA_VERSION).unwrap_or(1),
                content,
                author: by.to_owned(),
            })
            .collect();
        if documents.is_empty() {
            return Err(Fault::Stopped(ConfigError::VersionState.into()));
        }
        let from = Origin_ {
            rollback: true,
            ..Origin_::default()
        };
        let release = self.open(tx, by, reason, keyed, from, documents).await?;
        self.checked(tx, release).await?;
        Ok(release)
    }

    /// Two steps: this request, and the signatures that it asks for at once (CFG-052).
    pub(crate) async fn roll_back(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Rollback>,
        request: crate::RollbackRequest,
    ) -> Result<crate::RollbackResponse, Halt<ConfigError>> {
        let by = admitted.principal().staff_id();
        let Some(by) = by.filter(|_| admitted.holds("wallet.config.activate")) else {
            return Err(Halt::from(Refusal::from(GeneralError::NotAllowed)));
        };
        let keyed = Keyed::of(admitted, &request).map_err(Halt::from)?;
        let earlier = row(request.release_id);
        let shared = std::sync::Arc::new((by.to_string(), keyed, read(&request.reason).to_owned()));
        let asked = shared.clone();
        let made: Result<_, Fault> = ctx
            .transaction_boxed(Cause::operation("config.Rollback"), move |tx| {
                let asked = asked.clone();
                Box::pin(async move {
                    let (by, keyed, reason) = &*asked;
                    let release = self.gone_back(tx, by, keyed, reason, earlier).await?;
                    Ok((release, self.release_of(tx, release).await?))
                })
            })
            .await;
        let (release, shown) = halt(made)?;
        if shown.change_id.is_some() || shown.state != crate::ConfigState::Checked {
            return Ok(crate::RollbackResponse { release: shown });
        }
        let tag: Token = shown.etag;
        let release = self
            .open_change(ctx, id(release).map_err(Halt::from)?, tag, &shared.0)
            .await?;
        Ok(crate::RollbackResponse { release })
    }

    /// Whether a release was made by going back.
    pub(crate) async fn is_rollback(&self, tx: &mut Tx<'_>, release: RowId) -> Result<bool, Fault> {
        let origin = tx.optional::<Origin>((release,)).await?;
        Ok(origin.is_some_and(|(_, _, rollback)| rollback))
    }
}
