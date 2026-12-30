// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The package for the maker when he is asked for help (`OPS-112`): versions, digests of the
//! settings, the state of the parts, error codes and IDs. It is an export of the kind `help`, so
//! two persons sign it, it is watermarked, sealed and ends in time. The parts hand over typed
//! values with no field for a text, a name of a person or an amount; what a word could still
//! carry is withheld here.

use core::future::Future;

use kit_contract::{Code, EntityRef, Principal};
use kit_db::Context;
use kit_ids::{CauseId, EventId, Instant};

use crate::fault::Fault;
use crate::files::{Sheet, hex};
use crate::filters::plain;
use crate::module::OpsModule;
use crate::peers::{Down, Peers};
use crate::system::AREAS;

/// The kind of the export.
pub(crate) const HELP: &str = "help";
/// Stands where a value could be a number or an address of a person.
const WITHHELD: &str = "withheld";

/// One thing that the parts report for the package.
#[derive(Debug, Clone)]
pub enum HelpFact {
    /// Which release of a part runs.
    Version {
        /// The part.
        part: Code,
        /// Major, minor and patch.
        version: [u16; 3],
    },
    /// The digest of the settings with which a part runs, never a setting itself.
    Settings {
        /// The part.
        part: Code,
        /// SHA-256 of the settings.
        digest: [u8; 32],
    },
    /// A failure of the last days.
    Failure {
        /// The part.
        part: Code,
        /// What the caller was told.
        code: kit_errors::Code,
        /// The trace in the logs of the cell.
        trace: [u8; 16],
        /// When.
        at: Instant,
    },
}

/// Who knows versions, settings and failures of all parts.
pub trait Help: Send + Sync {
    /// The facts for the package.
    fn facts(&self, pass: &Principal) -> impl Future<Output = Result<Vec<HelpFact>, Down>> + Send;
}

fn word(code: &Code) -> String {
    let text = code.as_str();
    if plain(text) { text } else { WITHHELD }.to_owned()
}

/// An ID that names work of a program; one of a person, wallet or payment is withheld.
fn technical(id: &EntityRef) -> String {
    let id = id.as_str();
    let known = EventId::parse(id).is_ok() || CauseId::parse(id).is_ok();
    if known { id } else { WITHHELD }.to_owned()
}

fn row(about: &str, part: String, value: String, id: String, at: Option<Instant>) -> Vec<String> {
    let at = at.map(|at| at.unix_millis().to_string());
    vec![about.to_owned(), part, value, id, at.unwrap_or_default()]
}

fn told(fact: &HelpFact) -> Vec<String> {
    let none = String::new;
    match fact {
        HelpFact::Version { part, version } => {
            let [major, minor, patch] = version;
            let text = format!("{major}.{minor}.{patch}");
            row("version", word(part), text, none(), None)
        }
        HelpFact::Settings { part, digest } => {
            row("settings", word(part), hex(digest), none(), None)
        }
        HelpFact::Failure {
            part,
            code,
            trace,
            at,
        } => row(
            "failure",
            word(part),
            code.to_string(),
            hex(trace),
            Some(*at),
        ),
    }
}

impl<P: Peers> OpsModule<P> {
    /// The rows of the package. A part that does not answer is named as not known: what is
    /// broken is what the maker is asked about.
    pub(crate) async fn help_sheet(
        &self,
        context: &mut Context,
        principal: &Principal,
    ) -> Result<Sheet, Fault> {
        let mut rows = match self.peers.facts(principal).await {
            Ok(facts) => facts.iter().map(told).collect(),
            Err(Down) => vec![row(
                "version",
                "all".to_owned(),
                "not_known".to_owned(),
                String::new(),
                None,
            )],
        };
        for area in AREAS {
            for entry in self.area_entries(context, principal, area).await? {
                let id = entry.job_id.as_ref().map(technical);
                let (name, state) = (word(&entry.name), word(&entry.state));
                rows.push(row(
                    area,
                    name,
                    state,
                    id.unwrap_or_default(),
                    entry.seen_at,
                ));
            }
        }
        let header = ["about", "part", "value", "id", "at_ms"];
        Ok(Sheet {
            header: header.map(str::to_owned).to_vec(),
            rows,
            persons: 0,
        })
    }
}
