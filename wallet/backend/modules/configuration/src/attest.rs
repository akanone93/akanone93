// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The signed statement that a release is active in `test` (CFG-051). Only a cell named `test`
//! asks for it; a package leaves that cell only with it, and `live` reads it as evidence of the
//! test and never as a signature of a release.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use kit_db::{Cause, Context, DbError, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{Instant, StaffChangeId};

use crate::life::Fault;
use crate::module::{Configuration, Stop, damaged, database, id};
use crate::queries::{AttestAsk, AttestDrop, AttestOpen, AttestSign, Attestation, Unattested};
use crate::sealed::Release;
use crate::sign::{Activation, Outcome, Proposal, Signature, Subject, digest_of, signed_for};
use crate::signing::stored;

/// The statement about a stored release, and who cannot sign it.
pub(crate) fn statement(release: &Release) -> Option<(Activation, BTreeSet<&str>)> {
    let activation = Activation {
        release: id(release.id).ok()?.to_string(),
        digest: digest_of(&release.members),
        snapshot: release.number?,
        active_at: release.effective_at?,
    };
    let mut authors: BTreeSet<&str> = release.members.iter().map(|m| m.author.as_str()).collect();
    authors.insert(&release.preparer);
    Some((activation, authors))
}

/// The stored signatures of the statement about a release.
pub(crate) async fn attested(tx: &mut Tx<'_>, release: RowId) -> Result<Vec<Signature>, Fault> {
    let rows = tx.all::<Attestation>((release,)).await?;
    Ok(rows
        .into_iter()
        .filter_map(|(signer, key_id, bytes, at)| {
            let signed_at = Instant::parse(&at).ok()?;
            Some(Signature {
                signer,
                key_id,
                bytes,
                signed_at,
            })
        })
        .collect())
}

fn unreachable_staff() -> Stop {
    let after = Duration::from_secs(5);
    GeneralError::DependencyUnavailable { after }.into()
}

impl Configuration {
    async fn release_stored(&self, ctx: &mut Context, release: RowId) -> Result<Release, Stop> {
        let boundary = Boundary::new("config.ReleaseStored", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let done: Result<_, Fault> = ctx
            .transaction_boxed(Cause::operation("config.Export"), move |tx| {
                Box::pin(stored(tx, release))
            })
            .await;
        done.map_err(|fault| match fault {
            Fault::Stopped(stop) => stop,
            Fault::Database(error) => database(error),
        })
    }

    async fn open_statement(&self, ctx: &mut Context, release: RowId) -> Result<(), Stop> {
        let found = self.release_stored(ctx, release).await?;
        let (activation, _) = statement(&found).ok_or_else(|| damaged(()))?;
        let proposal = Proposal {
            content: Subject::Activation(activation),
            preparer: found.preparer.clone(),
        };
        let change = self.changes.prepare(proposal).await;
        let change = change.map_err(|_| unreachable_staff())?;
        let change = RowId::new(change.to_bytes());
        let boundary = Boundary::new("config.OpenStatement", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(Cause::operation("config.Export"), move |tx| {
            Box::pin(async move { tx.run::<AttestAsk>((release, change)).await })
        })
        .await
        .map_err(|e: DbError| database(e))?;
        Ok(())
    }

    async fn settle_statement(
        &self,
        ctx: &mut Context,
        release: RowId,
        change: RowId,
    ) -> Result<(), Stop> {
        let staff = StaffChangeId::from_bytes(*change.as_bytes()).map_err(damaged)?;
        let outcome = self.changes.outcome(staff).await;
        let signatures = match outcome.map_err(|_| unreachable_staff())? {
            Outcome::Open => return Ok(()),
            Outcome::Ended => None,
            Outcome::Signed(signatures) => {
                let found = self.release_stored(ctx, release).await?;
                let (activation, authors) = statement(&found).ok_or_else(|| damaged(()))?;
                let subject = Subject::Activation(activation);
                let trust = self.reader.trust();
                signed_for(trust, trust.cell(), &subject, &authors, &signatures).then(|| {
                    signatures
                        .into_iter()
                        .filter(|s| !authors.contains(s.signer.as_str()))
                        .collect::<Vec<_>>()
                })
            }
        };
        let signatures = Arc::new(signatures);
        let boundary = Boundary::new("config.SettleStatement", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(Cause::operation("config.Export"), move |tx| {
            let signatures = signatures.clone();
            Box::pin(async move {
                let Some(signatures) = signatures.as_ref() else {
                    tx.run::<AttestDrop>((release, change)).await?;
                    return Ok(());
                };
                for s in signatures {
                    let at = s.signed_at.to_string();
                    let params = (release, change, &*s.signer, &*s.key_id, &*s.bytes, &*at);
                    tx.optional::<AttestSign>(params).await?;
                }
                Ok::<_, DbError>(())
            })
        })
        .await
        .map_err(database)
    }

    /// In a cell named `test`: asks for the statement of every active release that has none
    /// and takes the signatures that hold.
    pub(crate) async fn collect_activations(&self, ctx: &mut Context) -> Result<(), Stop> {
        if self.reader.trust().cell().environment != "test" {
            return Ok(());
        }
        let new = ctx
            .read_boxed(|rx| Box::pin(rx.all::<Unattested>(())))
            .await
            .map_err(|e: DbError| database(e))?;
        for (release,) in new {
            self.open_statement(ctx, release).await?;
        }
        let open = ctx
            .read_boxed(|rx| Box::pin(rx.all::<AttestOpen>(())))
            .await
            .map_err(|e: DbError| database(e))?;
        for (release, change) in open {
            self.settle_statement(ctx, release, change).await?;
        }
        Ok(())
    }
}
