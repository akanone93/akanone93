// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a program gives up before it serves its first request (`ARC-081`): new rights, every
//! capability, every system call outside its list, every file outside its folders and every port
//! outside its list. A kernel that lacks one of these ends the start; there is no way around it.
//!
//! - [`give_up`]: the one call, made while the program has a single thread;
//! - [`hand`]: one file to one process of its own (`ARC-089`);
//! - [`quarantine`]: the states of a file of foreign origin (`SCR-060`).

mod child;
pub mod filter;
pub mod quarantine;

use std::path::PathBuf;

use caps::CapSet;
use landlock::{
    ABI, Access as _, AccessFs, AccessNet, CompatLevel, Compatible as _, NetPort, PathBeneath,
    PathFd, Ruleset, RulesetAttr as _, RulesetCreatedAttr as _, RulesetStatus, Scope,
};
use rustix::process::{DumpableBehavior, Resource, Rlimit, set_dumpable_behavior, setrlimit};

pub use child::{ChildLimits, HandFault, hand};

/// What a program keeps. Everything that is not named here is gone.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rules {
    /// Folders and files that stay readable. Nothing can be written.
    pub read: Vec<PathBuf>,
    /// Network access, or nothing: then no socket can be made.
    pub network: Option<Network>,
    /// Upper bounds of the process, for one that reads foreign files.
    pub bounds: Option<Bounds>,
}

/// The ports that stay usable. The addresses are limited by the rules of the network.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Network {
    /// Ports that the program may accept on.
    pub listen: Vec<u16>,
    /// Ports that the program may connect to.
    pub connect: Vec<u16>,
}

/// Upper bounds that the kernel holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bounds {
    /// Bytes of address space.
    pub memory: u64,
    /// Seconds of processor time.
    pub cpu_seconds: u64,
}

/// Why the program must not serve.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum Fault {
    /// A second thread exists, which would keep what is given up here.
    #[error("abilities must be given up while the program has one thread")]
    Threads,
    /// The kernel lacks something or refuses it.
    #[error("the kernel cannot take this ability: {0}")]
    Kernel(&'static str),
    /// A folder or file of the rules cannot be opened.
    #[error("a folder or file of the program cannot be opened")]
    Path,
}

fn kernel<E>(what: &'static str) -> impl FnOnce(E) -> Fault {
    move |_| Fault::Kernel(what)
}

/// Gives up everything that `rules` does not name.
///
/// # Errors
/// See [`Fault`]. After an error the program must end.
pub fn give_up(rules: &Rules) -> Result<(), Fault> {
    let threads = std::fs::read_dir("/proc/self/task").map_err(kernel("threads"))?;
    if threads.count() != 1 {
        return Err(Fault::Threads);
    }
    rustix::thread::set_no_new_privs(true).map_err(kernel("no new rights"))?;
    set_dumpable_behavior(DumpableBehavior::NotDumpable).map_err(kernel("no dumps"))?;
    drop_capabilities()?;
    bound(rules.bounds)?;
    confine(rules)?;
    filter::install(rules.network.is_some()).map_err(kernel("system calls"))
}

fn drop_capabilities() -> Result<(), Fault> {
    let fault = || kernel("capabilities");
    let held = caps::read(None, CapSet::Effective).map_err(fault())?;
    // Without the right to do it, the bounding set stays; with no new rights it gives nothing.
    if held.contains(&caps::Capability::CAP_SETPCAP) {
        caps::clear(None, CapSet::Bounding).map_err(fault())?;
    }
    let sets = [
        CapSet::Ambient,
        CapSet::Inheritable,
        CapSet::Effective,
        CapSet::Permitted,
    ];
    for set in sets {
        caps::clear(None, set).map_err(fault())?;
        if !caps::read(None, set).map_err(fault())?.is_empty() {
            return Err(Fault::Kernel("capabilities"));
        }
    }
    Ok(())
}

fn bound(bounds: Option<Bounds>) -> Result<(), Fault> {
    let limit = |resource, most| {
        let value = Rlimit {
            current: Some(most),
            maximum: Some(most),
        };
        setrlimit(resource, value).map_err(kernel("bounds"))
    };
    limit(Resource::Core, 0)?;
    let Some(bounds) = bounds else {
        return Ok(());
    };
    limit(Resource::As, bounds.memory)?;
    limit(Resource::Cpu, bounds.cpu_seconds)?;
    limit(Resource::Fsize, 0)
}

/// Files and ports, by landlock, with every right that the sixth version of it knows.
fn confine(rules: &Rules) -> Result<(), Fault> {
    let abi = ABI::V6;
    let fault = || kernel("files and connections");
    let mut set = Ruleset::default()
        .set_compatibility(CompatLevel::HardRequirement)
        .handle_access(AccessFs::from_all(abi))
        .map_err(fault())?
        .handle_access(AccessNet::from_all(abi))
        .map_err(fault())?
        .scope(Scope::from_all(abi))
        .map_err(fault())?
        .create()
        .map_err(fault())?;
    for path in &rules.read {
        let access = if path.is_dir() {
            AccessFs::ReadFile | AccessFs::ReadDir
        } else {
            AccessFs::ReadFile.into()
        };
        let file = PathFd::new(path).map_err(|_| Fault::Path)?;
        set = set
            .add_rule(PathBeneath::new(file, access))
            .map_err(fault())?;
    }
    let network = rules.network.clone().unwrap_or_default();
    let listen = network.listen.iter().map(|p| (*p, AccessNet::BindTcp));
    let connect = network.connect.iter().map(|p| (*p, AccessNet::ConnectTcp));
    for (port, access) in listen.chain(connect) {
        set = set.add_rule(NetPort::new(port, access)).map_err(fault())?;
    }
    let status = set.restrict_self().map_err(fault())?;
    if status.ruleset != RulesetStatus::FullyEnforced {
        return Err(Fault::Kernel("files and connections"));
    }
    Ok(())
}
