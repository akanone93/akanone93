// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Listing and withdrawing releases, and the results of trials.

use kit_contract::{Admitted, Halt, Token};
use kit_db::{Cause, Context, DbError, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::Instant;

use crate::module::{Configuration, Stop, damaged, database, etag_number, id, row, state};
use crate::queries::{AddTrial, Release, ReleasePage, Trial, VersionPage, Withdrawal};
use crate::{ConfigError, ConfigTrialKind, base64, op};

/// Kinds whose owner is this module (the table of kinds of the module document).
const OWN_KINDS: &[&str] = &[
    "institution",
    "brand",
    "calendar",
    "products",
    "features",
    "residency",
];
/// Versions in a page where the caller names no size, and at most.
const PAGE: u32 = 50;
const PAGE_MAX: u32 = 100;

fn gone() -> Stop {
    GeneralError::NotFound.into()
}

pub(crate) enum Fault {
    Stopped(Stop),
    Database(DbError),
}

impl From<DbError> for Fault {
    fn from(error: DbError) -> Self {
        Self::Database(error)
    }
}

impl From<Stop> for Fault {
    fn from(stop: Stop) -> Self {
        Self::Stopped(stop)
    }
}

impl Configuration {
    pub(crate) async fn page(
        &self,
        ctx: &mut Context,
        request: crate::ListVersionsRequest,
    ) -> Result<crate::ListVersionsResponse, Stop> {
        let size = request.page_size.unwrap_or(PAGE).clamp(1, PAGE_MAX);
        let after = match &request.page_token {
            Some(token) => Some(
                kit_ids::ConfigVersionId::parse(token.as_str())
                    .map(row)
                    .map_err(|_| GeneralError::NotFound)?,
            ),
            None => None,
        };
        let kind = request.kind.as_ref().map(|c| c.as_str().to_owned());
        let name = request.name.as_ref().map(|c| c.as_str().to_owned());
        let wanted = request.state.map(crate::module::word);
        let limit = i64::from(size);
        let (versions, releases, signatures) = ctx
            .read_boxed(move |rx| {
                let (kind, name) = (kind.clone(), name.clone());
                Box::pin(async move {
                    let params = (kind.as_deref(), name.as_deref(), wanted, after, limit);
                    let versions = rx.all::<VersionPage>(params).await?;
                    let releases = rx.all::<ReleasePage>(params).await?;
                    let ids: Vec<_> = releases.iter().map(|r| r.0).collect();
                    let signatures = rx.all::<crate::queries::Signatures>((&ids,)).await?;
                    Ok::<_, DbError>((versions, releases, signatures))
                })
            })
            .await
            .map_err(database)?;
        let signatures = signatures
            .into_iter()
            .map(crate::snapshots::signature)
            .collect::<Result<Vec<_>, _>>()?;
        let full = u32::try_from(versions.len()).map_err(damaged)? == size;
        let next = versions.last().filter(|_| full).map(|v| id(v.0));
        let next_page_token = match next.transpose()? {
            Some(last) => Some(Token::parse(&last.to_string()).map_err(damaged)?),
            None => None,
        };
        let versions = versions
            .into_iter()
            .map(|(v, r, k, n, no, s, c, h, b, by, why, st, tag)| {
                let found = (r, k, n, no, s, c, h, b, by, why, st, tag);
                self.versioned(v, found).map(|pair| pair.0)
            })
            .collect::<Result<_, _>>()?;
        let releases = releases
            .into_iter()
            .map(
                |(release, title, reason, word, tag, snapshot, effect, change, at, members)| {
                    let found = (
                        title, reason, word, tag, snapshot, effect, change, at, members,
                    );
                    let signed = signatures.iter().filter(|(of, _)| *of == release);
                    let signed = signed.map(|(_, s)| s.clone()).collect();
                    crate::module::release(release, found, signed)
                },
            )
            .collect::<Result<_, _>>()?;
        Ok(crate::ListVersionsResponse {
            versions,
            releases,
            next_page_token,
            as_of: self.clock.now(),
        })
    }

    /// Of two calls with the same token one takes effect; the other sees a changed release.
    pub(crate) async fn give_up(
        &self,
        ctx: &mut Context,
        request: crate::WithdrawRequest,
    ) -> Result<crate::WithdrawResponse, Halt<ConfigError>> {
        let release = row(request.release_id);
        let expected = etag_number(&request.etag).map_err(Halt::from)?;
        let token = request.etag;
        let cause = Cause::operation("config.Withdraw");
        let boundary = Boundary::new("config.GiveUp", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let done: Result<_, Fault> = ctx
            .transaction(cause, async move |tx| {
                let changed = tx.optional::<Withdrawal>((release, expected)).await?;
                let found = tx.optional::<Release>((release,)).await?;
                let found = crate::module::release(release, found.ok_or_else(gone)?, Vec::new())?;
                if changed.is_some() {
                    return Ok(found);
                }
                let open = !matches!(
                    state(crate::module::word(found.state))?,
                    crate::ConfigState::Active
                        | crate::ConfigState::Replaced
                        | crate::ConfigState::Withdrawn
                );
                let stop: Stop = if open || found.etag != token {
                    GeneralError::ChangedMeanwhile.into()
                } else {
                    ConfigError::VersionState.into()
                };
                Err(Fault::Stopped(stop))
            })
            .await;
        match done {
            Ok(release) => Ok(crate::WithdrawResponse { release }),
            Err(Fault::Stopped(stop)) => Err(stop.into()),
            Err(Fault::Database(error)) => Err(database(error).into()),
        }
    }

    /// Takes a result only from the owner of its kind. The request layer admits no other module
    /// than this one, so only its own kinds can pass.
    pub(crate) async fn trial(
        &self,
        tx: &mut Tx<'_>,
        _: &Admitted<op::PutTrial>,
        request: crate::PutTrialRequest,
    ) -> Result<crate::PutTrialResponse, Stop> {
        let kind = request.kind.as_str();
        if !OWN_KINDS.contains(&kind) {
            return Err(GeneralError::NotAllowed.into());
        }
        let run = match request.run {
            ConfigTrialKind::Trial => "trial",
            ConfigTrialKind::Silent => "silent",
        };
        let result = base64::decode(request.result.as_str());
        let result = result.ok_or(ConfigError::DocumentInvalid {
            path: crate::module::code("result")?,
        })?;
        let hash = request.content_hash.to_string();
        tx.run::<AddTrial>((kind, &hash, run, &result))
            .await
            .map_err(database)?;
        let at = tx
            .optional::<Trial>((kind, &hash, run))
            .await
            .map_err(database)?;
        let at = at.ok_or_else(|| damaged(()))?.0;
        Ok(crate::PutTrialResponse {
            recorded_at: Instant::parse(&at).map_err(damaged)?,
        })
    }
}
