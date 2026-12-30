// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A parser in a process of its own that ends afterwards (`CNX-057`): no environment, no
//! argument, the input on its standard input, a bounded answer, a bounded time. Keeping the
//! process from the network is the task of the deployment.

use std::io::{Read, Write};
use std::process::Stdio;
use std::thread;
use std::time::Duration;

/// One step of waiting.
const STEP: Duration = Duration::from_millis(2);

/// Why the process gave nothing that can be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IsolateFault {
    /// It could not be started.
    NotStarted,
    /// It did not end in time and was ended.
    TooSlow,
    /// It gave more than allowed.
    TooLarge,
    /// It ended with a fault.
    Failed,
}

/// Runs `program` on `input` and returns at most `most` bytes of its output.
///
/// # Errors
/// An [`IsolateFault`]; the process has ended then.
#[expect(
    clippy::disallowed_types,
    reason = "`CNX-057` asks for a process of its own; this is the one place that starts one"
)]
pub fn isolated(
    mut program: std::process::Command,
    input: Vec<u8>,
    most: usize,
    time: Duration,
) -> Result<Vec<u8>, IsolateFault> {
    program.env_clear().current_dir("/");
    program.stdin(Stdio::piped()).stdout(Stdio::piped());
    program.stderr(Stdio::null());
    let mut child = program.spawn().map_err(|_| IsolateFault::NotStarted)?;
    let mut into = child.stdin.take().ok_or(IsolateFault::NotStarted)?;
    let out = child.stdout.take().ok_or(IsolateFault::NotStarted)?;
    // Both sides run beside the wait, so that a process that reads or writes nothing cannot
    // hold the caller.
    let writer = thread::spawn(move || into.write_all(&input).is_ok());
    let limit = u64::try_from(most).unwrap_or(u64::MAX).saturating_add(1);
    let reader = thread::spawn(move || {
        let mut found = Vec::new();
        out.take(limit).read_to_end(&mut found).map(|_| found)
    });
    // The time is counted in steps of waiting; no clock is read.
    let mut steps = time.as_millis().checked_div(STEP.as_millis()).unwrap_or(0);
    let ended = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if steps > 0 => steps = steps.saturating_sub(1),
            _ => break None,
        }
        thread::sleep(STEP);
    };
    if ended.is_none() {
        child.kill().ok();
        child.wait().ok();
    }
    writer.join().ok();
    let found = reader.join().ok().and_then(Result::ok);
    let found = found.ok_or(IsolateFault::Failed)?;
    if found.len() > most {
        return Err(IsolateFault::TooLarge);
    }
    match ended {
        None => Err(IsolateFault::TooSlow),
        Some(status) if status.success() => Ok(found),
        Some(_) => Err(IsolateFault::Failed),
    }
}
