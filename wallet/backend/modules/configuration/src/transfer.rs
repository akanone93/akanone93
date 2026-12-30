// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Promotion and going back (CFG-050 to 052). Every release that
//! comes in this way takes the same checks and signatures as any other.

use std::collections::BTreeMap;

use kit_contract::{Admitted, Declared, Halt, Refusal, Token, Wire};
use kit_db::{Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::ConfigVersionId;

use crate::activate::{halt, hold};
use crate::checks::Finding;
use crate::life::Fault;
use crate::module::{Configuration, Stop, code, damaged, id, read, row};
use crate::package::{self, Package};
use crate::queries::{
    AddTrial, AddVersion, InForce, Intent, MarkChecked, Newest, Origin, Release, SetOrigin,
};
use crate::{ConfigError, base64, op};

/// The key of a request that makes a release, with what was asked.
#[derive(Clone)]
pub(crate) struct Keyed {
    pub(crate) intent: String,
    pub(crate) hash: String,
}

impl Keyed {
    pub(crate) fn of<O: Declared>(
        admitted: &Admitted<O>,
        request: &O::Request,
    ) -> Result<Self, Stop> {
        let scope = admitted.scope().ok_or_else(|| damaged(()))?;
        Ok(Self {
            intent: format!("{} {} {}", scope.principal, scope.operation, scope.key),
            hash: crate::sign::hash_hex(request.write().to_string().as_bytes()),
        })
    }

    /// The release that this key has made already.
    pub(crate) async fn made(&self, tx: &mut Tx<'_>) -> Result<Option<RowId>, Fault> {
        match tx.optional::<Intent>((&*self.intent,)).await? {
            None => Ok(None),
            Some((release, hash)) if hash == self.hash => Ok(Some(release)),
            Some(_) => Err(Fault::Stopped(GeneralError::KeyReused.into())),
        }
    }
}

/// Where a new release came from.
#[derive(Default)]
pub(crate) struct Origin_<'a> {
    source: Option<&'a str>,
    package: Option<&'a str>,
    rollback: bool,
}

/// One document that joins a new release.
pub(crate) struct Joining {
    pub(crate) kind: String,
    pub(crate) name: String,
    pub(crate) schema: i32,
    pub(crate) content: Vec<u8>,
    pub(crate) author: String,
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

/// The version of each document in force.
pub(crate) async fn bases(
    tx: &mut Tx<'_>,
    number: i64,
) -> Result<BTreeMap<(String, String), (Vec<u8>, i64, RowId)>, Fault> {
    let rows = tx.all::<InForce>((number,)).await?;
    Ok(rows
        .into_iter()
        .map(|(kind, name, number, content, _, version)| ((kind, name), (content, number, version)))
        .collect())
}

impl Configuration {
    /// A new draft release with these documents, each based on the version in force.
    pub(crate) async fn open(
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
        let boundary = Boundary::new("config.PromotePackage", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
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
        let boundary = Boundary::new("config.RollBack", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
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
