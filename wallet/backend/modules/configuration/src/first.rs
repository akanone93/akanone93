// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The signed first documents of a new cell (CFG-090): what `walletctl cell create` puts in
//! force before any person has signed in to the portal.

use std::collections::BTreeSet;

use kit_db::{Cause, Context, RowId, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{ConfigVersionId, Instant};

use crate::activate::{advance, hold};
use crate::checks::{self, Documents};
use crate::life::Fault;
use crate::module::{Configuration, Stop, damaged, database};
use crate::queries::{
    AddTrial, AddVersion, Approve, Begun, Cell, MarkChecked, NewRelease, Submission,
};
use crate::sign::{Content, Member, Signature, digest_of, hash_hex, signed, waited};
use crate::{ConfigEffect, ConfigError, json};

/// One release with its documents, and the signatures of two persons of the first staff key
/// list over it.
#[derive(Clone, Debug)]
pub struct FirstSet {
    /// The release, `cfg_…`.
    pub release: String,
    /// The earliest time at which it may act.
    pub not_before: Instant,
    /// Who wrote the documents. This person cannot sign them.
    pub author: String,
    /// Why.
    pub reason: String,
    /// Kind, name and the bytes of each document.
    pub documents: Vec<(String, String, Vec<u8>)>,
    /// The signatures over the release.
    pub signatures: Vec<Signature>,
}

impl FirstSet {
    fn members(&self) -> Vec<Member> {
        let member = |(kind, name, content): &(String, String, Vec<u8>)| Member {
            kind: kind.clone(),
            name: name.clone(),
            number: 1,
            content: content.clone(),
            author: self.author.clone(),
        };
        self.documents.iter().map(member).collect()
    }

    /// What the two persons sign.
    #[must_use]
    pub fn content(&self) -> Content {
        Content {
            release: self.release.clone(),
            digest: digest_of(&self.members()),
            not_before: self.not_before,
            // A cell without any document allows nothing, so the first ones loosen.
            effect: ConfigEffect::Loosens,
        }
    }
}

impl Configuration {
    /// The earliest time that the signed content and the waiting time after the last signature
    /// allow. Every program that follows the release checks the same.
    fn acts_at(&self, set: &FirstSet) -> Option<Instant> {
        let waited = waited(self.reader.trust(), &set.signatures)?;
        Instant::from_unix_millis(waited.max(set.not_before.unix_millis())).ok()
    }

    /// Checks the first documents without a database: the signatures of two persons who wrote
    /// none of them, the waiting time after the last one, and every check of a release.
    ///
    /// # Errors
    /// What does not hold, by its check and place. No document is taken in part.
    pub fn check_first(&self, set: &FirstSet) -> Result<(), Vec<String>> {
        let (trust, wrong) = (self.reader.trust(), |text: &str| vec![text.to_owned()]);
        ConfigVersionId::parse(&set.release).map_err(|_| wrong("release"))?;
        let authors = BTreeSet::from([set.author.as_str()]);
        if !signed(trust, &set.content(), &authors, &set.signatures) {
            return Err(wrong("signatures"));
        }
        if self.acts_at(set).is_none_or(|at| at > self.clock.now()) {
            return Err(wrong("waiting time"));
        }
        let mut all = Documents::new();
        for (kind, name, content) in &set.documents {
            let place = || vec![format!("document {kind}.{name}")];
            let value = json::parse(content).ok_or_else(place)?;
            if all.insert((kind.clone(), name.clone()), value).is_some() {
                return Err(place());
            }
        }
        let (mut found, _) = checks::all_of(&self.today(), self.reader.pack(), &all);
        if trust.cell().environment != "test" {
            checks::live(&self.today(), self.reader.pack(), &mut found);
        }
        self.leave_to_owners(&all, &mut found);
        self.try_readers(&all, &mut found);
        let failed = found.iter().filter(|f| f.failed);
        let failed: Vec<_> = failed.map(|f| format!("{} {}", f.code, f.place)).collect();
        if !failed.is_empty() {
            return Err(failed);
        }
        // The engine would refuse to start with rules that it cannot read.
        let rules = self.reader.compiler().compile(&all);
        rules.map(drop).map_err(|place| vec![place])
    }

    /// Puts the first documents of a new cell in force, all or none. This is the last step of
    /// the set-up: once it is done, the code of the cell is used up.
    ///
    /// # Errors
    /// `WLT-1567` for a cell that has a release already, `InvalidRequest` for a set that
    /// [`check_first`](Self::check_first) refuses, and the database.
    pub async fn begin(
        &self,
        ctx: &mut Context,
        set: &FirstSet,
    ) -> Result<(), kit_contract::Refusal<ConfigError>> {
        if self.check_first(set).is_err() {
            return Err(invalid().into());
        }
        let boundary = Boundary::new("config.Begin", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let change = kit_ids::StaffChangeId::new(self.clock.as_ref(), self.random.as_ref());
        let change = RowId::new(change.to_bytes());
        let done: Result<(), Fault> = ctx
            .transaction_boxed(Cause::operation("config.Begin"), move |tx| {
                Box::pin(async move { self.store_first(tx, set, change).await })
            })
            .await;
        done.map_err(|fault| match fault {
            Fault::Stopped(stop) => stop,
            Fault::Database(error) => database(error),
        })
    }

    async fn store_first(
        &self,
        tx: &mut Tx<'_>,
        set: &FirstSet,
        change: RowId,
    ) -> Result<(), Fault> {
        // Two set-ups at the same time: the second one waits here and then finds a release.
        hold(tx).await?;
        if tx.optional::<Begun>(()).await?.is_some() {
            return Err(Fault::Stopped(ConfigError::InstitutionExists.into()));
        }
        let own = &self.reader.trust().cell().environment;
        let cell = tx.optional::<Cell>(()).await?;
        if cell.is_none_or(|(environment,)| environment != *own) {
            return Err(stop(damaged(())));
        }
        let release = ConfigVersionId::parse(&set.release).map_err(|e| stop(damaged(e)))?;
        let release = RowId::new(release.to_bytes());
        let (author, reason) = (set.author.as_str(), set.reason.as_str());
        tx.run::<NewRelease>((release, "first documents", reason, author))
            .await?;
        for (kind, name, content) in &set.documents {
            let id = ConfigVersionId::new(self.clock.as_ref(), self.random.as_ref());
            let id = RowId::new(id.to_bytes());
            let params = (
                id, release, &**kind, &**name, 1, &**content, None, author, reason,
            );
            tx.run::<AddVersion>(params).await?;
            // An empty cell has no day on which a document could be tried.
            if matches!(
                kind.as_str(),
                "limits" | "fees" | "commission" | "rates" | "risk_rules"
            ) {
                let hash = hash_hex(content);
                tx.run::<AddTrial>((kind, &hash, "trial", b"")).await?;
            }
        }
        let (tag,) = tx
            .optional::<MarkChecked>((release,))
            .await?
            .ok_or_else(changed)?;
        let not_before = set.not_before.to_string();
        let params = (release, tag, change, "loosens", &*not_before);
        let opened = tx.optional::<Submission>(params).await?;
        opened.and_then(|(tag,)| tag).ok_or_else(changed)?;
        for s in &set.signatures {
            let at = s.signed_at.to_string();
            let params = (release, change, &*s.signer, &*s.key_id, &*s.bytes, &*at);
            tx.optional::<Approve>(params).await?;
        }
        let acts_at = self.acts_at(set).ok_or_else(changed)?.to_string();
        for state in ["approved", "scheduled", "active"] {
            let at = (state == "scheduled").then_some(&*acts_at);
            if !advance(tx, release, None, state, at).await? {
                return Err(changed());
            }
        }
        Ok(())
    }
}

fn stop(of: Stop) -> Fault {
    Fault::Stopped(of)
}

fn changed() -> Fault {
    stop(ConfigError::VersionState.into())
}

fn invalid() -> kit_errors::GeneralError {
    kit_errors::GeneralError::InvalidRequest { field: "documents" }
}
