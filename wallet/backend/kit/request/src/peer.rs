// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A caller is what its certificate names (`ARC-084`, `SCR-041`), never what a message says.
//! TLS itself stands behind [`Certificate`]: who implements it gives only a certificate whose
//! chain it has checked in a TLS 1.3 handshake with certificates on both sides.

use std::time::Duration;

use kit_contract::{Hash, Module, Principal};
use kit_errors::GeneralError;
use kit_ids::{CellId, Instant};
use proofs::{Env, Word as _};

use crate::table::{Part, may_call, permits, reads, shares_any, tells};

/// The longest life of the certificate of a program.
pub const LONGEST_CERTIFICATE: Duration = Duration::from_secs(3600);

/// What a verified certificate of the other side says.
pub trait Certificate {
    /// The names of type URI.
    fn names(&self) -> &[String];
    /// From when on it is valid.
    fn not_before(&self) -> Instant;
    /// From when on it is not.
    fn not_after(&self) -> Instant;
}

/// The cell, environment and program that receive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Home {
    /// The cell.
    pub cell: CellId,
    /// The environment.
    pub env: Env,
    /// The program.
    pub part: Part,
}

impl Home {
    /// The identity of a program of this cell: `spiffe://<cell>.<environment>/<part>`.
    #[must_use]
    pub fn identity(&self, part: Part) -> String {
        format!(
            "spiffe://{}.{}/{}",
            self.cell,
            self.env.write(),
            part.name()
        )
    }
}

/// The keyed hash of the network address of a request. Only a program at the edge sees the
/// address; it hashes it under its own key and hands on the hash. No other caller may.
///
/// # Errors
/// `WLT-0005` for a caller that is not at the edge, `WLT-0001` for what is no hash.
pub fn network(peer: &Peer, stated: Option<&str>) -> Result<Option<Hash>, GeneralError> {
    let Some(stated) = stated else {
        return Ok(None);
    };
    if !matches!(peer.part(), Part::Edge(_)) {
        return Err(GeneralError::NotAllowed);
    }
    let field = "network";
    Hash::parse(stated)
        .map(Some)
        .map_err(|_| GeneralError::InvalidRequest { field })
}

/// A program that may call this one. Made only by [`admit`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Peer {
    part: Part,
    home: Home,
    follows_only: bool,
}

/// The operations that give the signed lists. Every program of the cell that serves persons may
/// ask them by its certificate alone: every part must know what has ended (`IDN-054`).
pub const LIST_OPERATIONS: [&str; 2] = ["identity.WatchEnded", "staff.WatchLists"];

/// Admits the other side of a connection by its certificate.
///
/// # Errors
/// `WLT-0005`, without telling which check failed: a certificate that is not valid now or lives
/// longer than an hour, not exactly one name, a name of another cell or environment or of no
/// program, or a program that the call table does not let call this one.
pub fn admit(
    certificate: &impl Certificate,
    home: Home,
    now: Instant,
) -> Result<Peer, GeneralError> {
    let part = named(certificate, home, now)?;
    if !permits(part, home.part) {
        return Err(GeneralError::NotAllowed);
    }
    Ok(Peer {
        part,
        home,
        follows_only: false,
    })
}

/// Admits a program that the call table does not let call this one, for the lists alone.
///
/// # Errors
/// `WLT-0005` as [`admit`], for a program of the edge or this program itself, and where this
/// program owns no list.
pub fn admit_follower(
    certificate: &impl Certificate,
    home: Home,
    now: Instant,
) -> Result<Peer, GeneralError> {
    let part = named(certificate, home, now)?;
    let owners = [Module::Identity, Module::Staff].map(Part::home);
    if matches!(part, Part::Edge(_)) || part == home.part || !owners.contains(&Some(home.part)) {
        return Err(GeneralError::NotAllowed);
    }
    Ok(Peer {
        part,
        home,
        follows_only: true,
    })
}

/// Admits a program that the call table does not let call this one, for its events alone.
///
/// # Errors
/// `WLT-0005` as [`admit`], for a program of the edge or this program itself, and where no module
/// of this program gets the events of one there.
pub fn admit_teller(
    certificate: &impl Certificate,
    home: Home,
    now: Instant,
) -> Result<Peer, GeneralError> {
    let part = named(certificate, home, now)?;
    if matches!(part, Part::Edge(_)) || part == home.part || !tells(part, home.part) {
        return Err(GeneralError::NotAllowed);
    }
    Ok(Peer {
        part,
        home,
        follows_only: true,
    })
}

/// Admits this program itself, for a call from one of its modules to another one. Such a call
/// comes through the memory of the program and never over a connection, where [`admit`] refuses
/// a program that names itself. The module map decides as for every other call.
#[must_use]
pub const fn admit_itself(home: Home) -> Peer {
    Peer {
        part: home.part,
        home,
        follows_only: false,
    }
}

/// The program that a certificate of this cell names, if it is valid now.
fn named(certificate: &impl Certificate, home: Home, now: Instant) -> Result<Part, GeneralError> {
    let refused = GeneralError::NotAllowed;
    let [name] = certificate.names() else {
        return Err(refused);
    };
    let (from, until) = (certificate.not_before(), certificate.not_after());
    let life = until.unix_millis().checked_sub(from.unix_millis());
    let longest = i64::try_from(LONGEST_CERTIFICATE.as_millis()).unwrap_or(0);
    let short = life.is_some_and(|life| life > 0 && life <= longest);
    if !short || now < from || now >= until {
        return Err(refused);
    }
    let cell = format!("spiffe://{}.{}/", home.cell, home.env.write());
    let part = name.strip_prefix(&cell).and_then(Part::named);
    part.ok_or(refused)
}

impl Peer {
    /// The program that calls.
    #[must_use]
    pub const fn part(&self) -> Part {
        self.part
    }

    /// The cell of both.
    #[must_use]
    pub const fn cell(&self) -> CellId {
        self.home.cell
    }

    /// Whether this program may ask the lists and tell its events, and nothing else.
    #[must_use]
    pub const fn follows_only(&self) -> bool {
        self.follows_only
    }

    /// The principal of a call without a person. The module that the message names counts only
    /// if the program of the certificate holds it and the map lets it call a module here.
    ///
    /// # Errors
    /// `WLT-0005` otherwise, and for a purpose that is not registered for the module.
    pub fn module(&self, claimed: Module, purpose: &str) -> Result<Principal, GeneralError> {
        let here = |to: &Module| self.home.part.hosts(*to);
        let open = [Module::Configuration, Module::Parties];
        let may = Module::ALL.iter().filter(|to| here(to)).any(|to| {
            let named = reads(claimed, *to) || shares_any(claimed, *to);
            may_call(claimed, *to) || named || open.contains(to)
        }) || PASSED_HERE.contains(&(claimed, self.home.part));
        if self.follows_only || !self.part.hosts(claimed) || !may {
            return Err(GeneralError::NotAllowed);
        }
        Principal::module(self.home.cell, claimed, purpose).ok_or(GeneralError::NotAllowed)
    }
}

/// The connections of single modules that the column "May call" does not hold.
const PASSED_HERE: &[(Module, Part)] = &[
    (Module::Connectors, Part::Shared("engine")),
    (Module::Identity, Part::Shared("pin")),
    (Module::Identity, Part::Shared("guard")),
    (Module::Business, Part::Shared("guard")),
    (Module::Staff, Part::Shared("guard")),
];
