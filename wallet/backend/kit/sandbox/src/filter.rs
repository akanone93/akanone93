// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The list of system calls (`ARC-081`). A call outside it, or with an argument outside its
//! rule, ends the process. Numbers and values are those of the machine `x86_64`; on another
//! machine no list exists and no program starts.

use std::collections::BTreeMap;

use seccompiler::{
    BpfProgram, SeccompAction, SeccompCmpArgLen, SeccompCmpOp, SeccompCondition, SeccompFilter,
    SeccompRule, TargetArch, apply_filter_all_threads,
};

/// Calls of every program, whatever their arguments: memory without new code, files that are
/// open or that the file rules allow, threads and their waiting, time, chance and the end.
const ALWAYS: &[i64] = &[
    0, 1, 3, 5, 7, 8, 11, 12, 13, 14, 15, 17, 19, 20, 24, 25, 28, 35, 39, 60, 63, 72, 79, 96, 102,
    104, 107, 108, 131, 186, 202, 204, 217, 218, 219, 228, 230, 231, 257, 262, 271, 273, 318, 332,
    334,
];

/// Calls of a program with network: sockets, the loop of events and threads.
const NETWORK: &[i64] = &[
    32, 42, 43, 45, 48, 49, 50, 51, 52, 53, 54, 55, 213, 232, 233, 281, 288, 290, 291, 292, 293,
    441, 435,
];

const MMAP: i64 = 9;
const MPROTECT: i64 = 10;
const IOCTL: i64 = 16;
const SOCKET: i64 = 41;
const SENDTO: i64 = 44;
const SENDMSG: i64 = 46;
const CLONE: i64 = 56;
const PRCTL: i64 = 157;
const TGKILL: i64 = 234;
const PRLIMIT: i64 = 302;
const CLONE3: i64 = 435;

const EXECUTABLE: u64 = 4;
const NEW_THREAD: u64 = 0x1_0000;
const FAST_OPEN: u64 = 0x2000_0000;
const NONBLOCKING: u64 = 0x5421;
const SET_NAME: u64 = 15;
const SET_REGION_NAME: u64 = 0x5356_4d41;
const NOT_IMPLEMENTED: u32 = 38;

type Lists = BTreeMap<i64, Vec<SeccompRule>>;

fn condition(
    argument: u8,
    op: SeccompCmpOp,
    value: u64,
) -> Result<SeccompCondition, seccompiler::BackendError> {
    let width = if matches!(op, SeccompCmpOp::MaskedEq(_)) || argument == 1 {
        SeccompCmpArgLen::Dword
    } else {
        SeccompCmpArgLen::Qword
    };
    SeccompCondition::new(argument, width, op, value)
}

fn when(argument: u8, op: SeccompCmpOp, value: u64) -> Result<SeccompRule, seccompiler::Error> {
    Ok(SeccompRule::new(vec![condition(argument, op, value)?])?)
}

fn network(list: &mut Lists) -> Result<(), seccompiler::Error> {
    use SeccompCmpOp::{Eq, MaskedEq};
    list.extend(NETWORK.iter().map(|number| (*number, Vec::new())));
    // Only TCP and local sockets: UDP and other protocols would pass the rules of the ports.
    let mut sockets = Vec::new();
    for (family, protocol) in [(1, 0), (2, 0), (2, 6), (10, 0), (10, 6)] {
        sockets.push(SeccompRule::new(vec![
            condition(0, Eq, family)?,
            condition(1, MaskedEq(0xf), 1)?,
            condition(2, Eq, protocol)?,
        ])?);
    }
    list.insert(SOCKET, sockets);
    // A send with fast open would connect without the rules of the ports.
    list.insert(SENDTO, vec![when(3, MaskedEq(FAST_OPEN), 0)?]);
    list.insert(SENDMSG, vec![when(2, MaskedEq(FAST_OPEN), 0)?]);
    list.insert(CLONE, vec![when(0, MaskedEq(NEW_THREAD), NEW_THREAD)?]);
    list.insert(IOCTL, vec![when(1, Eq, NONBLOCKING)?]);
    Ok(())
}

fn lists(with_network: bool) -> Result<Lists, seccompiler::Error> {
    use SeccompCmpOp::{Eq, MaskedEq};
    let mut list: Lists = ALWAYS.iter().map(|number| (*number, Vec::new())).collect();
    for number in [MMAP, MPROTECT] {
        list.insert(number, vec![when(2, MaskedEq(EXECUTABLE), 0)?]);
    }
    let own = u64::from(std::process::id());
    list.insert(TGKILL, vec![when(0, Eq, own)?]);
    let names = [SET_NAME, SET_REGION_NAME];
    let names: Result<Vec<_>, _> = names.iter().map(|n| when(0, Eq, *n)).collect();
    list.insert(PRCTL, names?);
    // Limits can be read, never set.
    list.insert(PRLIMIT, vec![when(2, Eq, 0)?]);
    if with_network {
        network(&mut list)?;
    }
    Ok(list)
}

/// The filter that ends the process at a call outside the list of this kind of program.
///
/// # Errors
/// The machine is not `x86_64`, or the list cannot be compiled.
pub fn allow(with_network: bool) -> Result<BpfProgram, seccompiler::Error> {
    let filter = SeccompFilter::new(
        lists(with_network)?,
        SeccompAction::KillProcess,
        SeccompAction::Allow,
        TargetArch::x86_64,
    )?;
    Ok(filter.try_into()?)
}

/// The newer call for threads holds its arguments in memory, where no filter sees them. It is
/// answered as missing, so that the library of the machine takes the older one.
fn hide_clone3() -> Result<BpfProgram, seccompiler::Error> {
    let filter = SeccompFilter::new(
        BTreeMap::from([(CLONE3, Vec::new())]),
        SeccompAction::Allow,
        SeccompAction::Errno(NOT_IMPLEMENTED),
        TargetArch::x86_64,
    )?;
    Ok(filter.try_into()?)
}

pub(crate) fn install(with_network: bool) -> Result<(), seccompiler::Error> {
    if !cfg!(target_arch = "x86_64") {
        return Err(seccompiler::Error::EmptyFilter);
    }
    let allowed = allow(with_network)?;
    if with_network {
        apply_filter_all_threads(&hide_clone3()?)?;
    }
    apply_filter_all_threads(&allowed)
}
