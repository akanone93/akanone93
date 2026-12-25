// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The plan of a rebuild as data (RCV-004): what the new cell takes, from where, and with which
//! check. What is not in the plan is refused, and so is everything of the old cell that was not
//! compared with the roots.

use proofs::Hash;

use crate::Fault;
use crate::witnessed::Witnessed;

/// A kind of thing that a new cell is built from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Taken {
    /// The programs.
    Programs,
    /// The configuration of machines and network.
    MachineConfiguration,
    /// Scripts.
    Scripts,
    /// Keys, certificates and credentials.
    Keys,
    /// Data of the old cell.
    Data,
    /// Confirmations, statements and messages that prove a movement or change.
    Proofs,
}

/// Where something is offered from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    /// The release line.
    ReleaseLine,
    /// A ceremony for the new cell.
    Ceremony,
    /// The archive.
    Archive,
    /// The old cell itself: a disk, a database, a machine.
    OldCell,
}

/// What something must pass.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Check {
    /// The release line lists exactly these bytes for this kind.
    Released,
    /// A ceremony for the new cell has made it, and the old cell never had it.
    NewCeremony,
    /// These bytes are an entry under the witnessed root.
    UnderRoot,
}

/// One row of the plan.
#[derive(Clone, Copy, Debug)]
pub struct Step {
    /// What is taken.
    pub taken: Taken,
    /// From where.
    pub from: Source,
    /// With which check.
    pub check: Check,
}

const fn step(taken: Taken, from: Source, check: Check) -> Step {
    Step { taken, from, check }
}

/// The whole plan. Proofs are checked once more one by one when they are replayed.
pub const PLAN: [Step; 6] = [
    step(Taken::Programs, Source::ReleaseLine, Check::Released),
    step(
        Taken::MachineConfiguration,
        Source::ReleaseLine,
        Check::Released,
    ),
    step(Taken::Scripts, Source::ReleaseLine, Check::Released),
    step(Taken::Keys, Source::Ceremony, Check::NewCeremony),
    step(Taken::Data, Source::Archive, Check::UnderRoot),
    step(Taken::Proofs, Source::Archive, Check::UnderRoot),
];

/// Who can say where something comes from. None of them is the old cell. No answer is a no.
pub trait Origins {
    /// Whether the release line lists these bytes as this kind.
    ///
    /// # Errors
    /// [`Fault::Port`].
    fn released(&self, taken: Taken, digest: Hash) -> Result<bool, Fault>;

    /// Whether a ceremony for this new cell has made this key.
    ///
    /// # Errors
    /// [`Fault::Port`].
    fn made_for(&self, new_cell: &str, digest: Hash) -> Result<bool, Fault>;

    /// Whether the old cell has had this key.
    ///
    /// # Errors
    /// [`Fault::Port`].
    fn had_by_old_cell(&self, digest: Hash) -> Result<bool, Fault>;
}

/// Takes a thing into the new cell, or refuses it. Data and proofs may be read from a part of
/// the old cell too, if they are the same, byte for byte, as what the roots cover.
///
/// # Errors
/// [`Fault::Closed`] for everything that the plan does not allow, and the faults of the ports.
pub fn admit(
    (taken, from): (Taken, Source),
    bytes: &[u8],
    new_cell: &str,
    origins: &impl Origins,
    witnessed: &Witnessed,
) -> Result<Step, Fault> {
    let step = PLAN.into_iter().find(|s| s.taken == taken);
    let step = step.ok_or(Fault::Closed)?;
    let compared = step.check == Check::UnderRoot && from == Source::OldCell;
    if from != step.from && !compared {
        return Err(Fault::Closed);
    }
    let digest = Hash::of(bytes);
    let passes = match step.check {
        Check::Released => origins.released(taken, digest)?,
        Check::NewCeremony => {
            origins.made_for(new_cell, digest)? && !origins.had_by_old_cell(digest)?
        }
        Check::UnderRoot => witnessed.covered.contains(digest.as_bytes()),
    };
    if passes { Ok(step) } else { Err(Fault::Closed) }
}
