// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The hook of the owner of a kind (PRL-050, 052): it checks a version, makes its trial run and
//! says what notice a start needs. Without its word the version stays unchecked.

use std::future::Future;
use std::pin::Pin;

use kit_contract::{Code, EventSet};
use kit_db::{RowId, Tx};
use kit_ids::Instant;
use serde_json::{Value, json};

use crate::ConfigError;
use crate::checks::{Documents, Finding};
use crate::module::{Configuration, Stop, code, database};
use crate::queries::{AddTrial, MemberHashes};
use crate::values::Unanswered;

/// The largest result of a trial that is stored.
const LARGEST_RESULT: usize = 262_144;

/// An answer of the owner of a kind.
pub type Answer<'a, T> = Pin<Box<dyn Future<Output = Result<T, Unanswered>> + Send + 'a>>;

/// One changed document as the owner gets it.
#[derive(Debug, Clone, Copy)]
pub struct Draft<'a> {
    /// The kind of the document.
    pub kind: &'a str,
    /// Its name.
    pub name: &'a str,
    /// The hash of its content in hexadecimal; the word of the owner repeats it.
    pub content_hash: &'a str,
    /// All documents in force.
    pub before: &'a Documents,
    /// All documents as the release would put them in force.
    pub after: &'a Documents,
}

/// What the owner says about one content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Word {
    /// The content that was checked and tried.
    pub content_hash: String,
    /// Every fault of its check; empty for a pass.
    pub faults: Vec<Code>,
    /// Movements affected, change in income and commission, and new refusals, as the approver
    /// sees them. Not empty.
    pub trial: Vec<u8>,
}

/// What a start at a given time needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Notice {
    /// Nothing gets dearer where notice is asked for.
    None,
    /// The start is late enough; customers are told before it.
    Due,
    /// The start gives less notice than a served place asks for.
    TooShort,
}

/// The module that owns the values of some kinds.
pub trait Owner: Send + Sync {
    /// The kinds that it owns.
    fn kinds(&self) -> &'static [&'static str];
    /// Checks one version and makes its trial run.
    fn check<'a>(&'a self, draft: Draft<'a>) -> Answer<'a, Word>;
    /// Asks what a start at `start` needs if customers can be told from `known_at`.
    fn notice<'a>(
        &'a self,
        draft: Draft<'a>,
        start: Instant,
        known_at: Instant,
    ) -> Answer<'a, Notice>;
}

const fn missing(field: &'static str) -> kit_contract::Misfit {
    kit_contract::Misfit {
        field,
        rule: kit_contract::Rule::Missing,
    }
}

/// `config.priceChangeScheduled`: fees get dearer at a set time; customers are told before it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriceChangeScheduled {
    /// The release.
    pub release_id: String,
    /// The start.
    pub effective_at: String,
    /// The documents concerned, as `kind.name`.
    pub documents: Vec<String>,
}

impl EventSet for PriceChangeScheduled {
    const KINDS: &'static [&'static str] = &["config.priceChangeScheduled.v1"];

    fn kind(&self) -> &'static str {
        "config.priceChangeScheduled.v1"
    }

    fn data(&self) -> Value {
        json!({
            "release_id": self.release_id,
            "effective_at": self.effective_at,
            "documents": self.documents,
        })
    }

    fn read(kind: &str, data: Value) -> Result<Option<Self>, kit_contract::Misfit> {
        if !Self::KINDS.contains(&kind) {
            return Ok(None);
        }
        let text = |name: &'static str| {
            let found = data.get(name).and_then(Value::as_str);
            found.map(str::to_owned).ok_or(missing(name))
        };
        let documents = data.get("documents").and_then(Value::as_array);
        let documents = documents.ok_or(missing("documents"))?;
        Ok(Some(Self {
            release_id: text("release_id")?,
            effective_at: text("effective_at")?,
            documents: documents
                .iter()
                .filter_map(|d| d.as_str().map(str::to_owned))
                .collect(),
        }))
    }
}

kit_events::published!(PriceChangeScheduled: source = "config", module = crate::Storage, subscribers = [
    "messages" => ["config.priceChangeScheduled.v1"],
]);

fn fault(code: &'static str, kind: &str, name: &str, path: &str) -> Finding {
    Finding {
        code,
        failed: true,
        place: format!("{kind}.{name}.{path}"),
    }
}

impl Configuration {
    /// The owner of the values of a kind: every check of a release asks it.
    #[must_use]
    pub fn with_owner(mut self, owner: std::sync::Arc<dyn Owner>) -> Self {
        self.owners.push(owner);
        self
    }

    fn owner_of(&self, kind: &str) -> Option<&dyn Owner> {
        let mut owners = self.owners.iter();
        owners
            .find(|o| o.kinds().contains(&kind))
            .map(AsRef::as_ref)
    }

    /// Whether a module owns the values of this kind, which then needs no schema here.
    pub(crate) fn owned(&self, kind: &str) -> bool {
        self.owner_of(kind).is_some()
    }

    /// Removes the finding that a kind is unknown for documents that an owner checks.
    pub(crate) fn leave_to_owners(&self, documents: &Documents, found: &mut Vec<Finding>) {
        found.retain(|finding| {
            let unknown = finding.code == "unknown_kind";
            !(unknown
                && documents.keys().any(|(kind, name)| {
                    self.owned(kind) && finding.place == format!("{kind}.{name}.kind")
                }))
        });
    }

    /// Asks each owner about each member of its kinds and records the trial of the content
    /// that it answered for.
    pub(crate) async fn ask_owners(
        &self,
        tx: &mut Tx<'_>,
        release: RowId,
        before: &Documents,
        after: &Documents,
        found: &mut Vec<Finding>,
    ) -> Result<(), Stop> {
        if self.owners.is_empty() {
            return Ok(());
        }
        let members = tx.all::<MemberHashes>((release,)).await.map_err(database)?;
        for (kind, name, content_hash) in members {
            let Some(owner) = self.owner_of(&kind) else {
                continue;
            };
            let draft = Draft {
                kind: &kind,
                name: &name,
                content_hash: &content_hash,
                before,
                after,
            };
            let Ok(word) = owner.check(draft).await else {
                found.push(fault("owner_silent", &kind, &name, "trial"));
                continue;
            };
            if word.content_hash != content_hash {
                found.push(fault("owner_other_version", &kind, &name, "trial"));
            } else if !word.faults.is_empty() {
                for path in &word.faults {
                    found.push(fault("owner_refused", &kind, &name, path.as_str()));
                }
            } else if word.trial.is_empty() || word.trial.len() > LARGEST_RESULT {
                found.push(fault("trial_missing", &kind, &name, "trial"));
            } else {
                tx.run::<AddTrial>((&kind, &content_hash, "trial", &word.trial))
                    .await
                    .map_err(database)?;
            }
        }
        Ok(())
    }

    /// The documents of a release for which customers have to be told before `start`. An owner
    /// that does not answer and a start without enough notice stop the schedule (PRL-052).
    pub(crate) async fn notices_due(
        &self,
        tx: &mut Tx<'_>,
        release: RowId,
        before: &Documents,
        after: &Documents,
        start: Instant,
    ) -> Result<Vec<String>, Stop> {
        let mut due = Vec::new();
        let members = tx.all::<MemberHashes>((release,)).await.map_err(database)?;
        for (kind, name, content_hash) in members {
            let Some(owner) = self.owner_of(&kind) else {
                continue;
            };
            let draft = Draft {
                kind: &kind,
                name: &name,
                content_hash: &content_hash,
                before,
                after,
            };
            let answer = owner.notice(draft, start, self.clock.now()).await;
            let answer = answer.map_err(|Unanswered| {
                let after = std::time::Duration::from_secs(1);
                kit_errors::GeneralError::DependencyUnavailable { after }
            })?;
            match answer {
                Notice::None => {}
                Notice::Due => due.push(format!("{kind}.{name}")),
                Notice::TooShort => {
                    let path = code("notice_too_short")?;
                    return Err(ConfigError::DocumentInvalid { path }.into());
                }
            }
        }
        Ok(due)
    }
}
