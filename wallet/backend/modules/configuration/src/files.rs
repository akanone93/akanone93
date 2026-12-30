// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Export, import and comparison of canonical files (CFG-054, 055). An import makes drafts.

use std::collections::BTreeSet;

use kit_contract::{Admitted, Hash};
use kit_db::{Cause, Context, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use serde_json::Value;

use crate::attest::attested;
use crate::checks::Documents;
use crate::life::Fault;
use crate::module::{Configuration, Stop, code, damaged, database, in_force, read, row};
use crate::package;
use crate::queries::{InForce, Newest, Trials};
use crate::transfer::{Joining, Keyed, Origin_, bases};
use crate::{ConfigDifference, ConfigDifferenceSide, ConfigError, ConfigFile, base64, json, op};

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
                // Without the signed statement of its activation no package leaves.
                let statement = attested(tx, row(wanted)).await?;
                if statement.len() >= 2 {
                    let bytes = package::write(&release, &wanted.to_string(), &trials, &statement);
                    package = Some(bytes.ok_or_else(|| Fault::Stopped(damaged(())))?);
                }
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
        let boundary = Boundary::new("config.ExportFiles", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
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
                crate::module::admit(&kind, &name, &value, self.owned(&kind))?;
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
}
