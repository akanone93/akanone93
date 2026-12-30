// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One file to one process of its own (`ARC-089`). The process gets the bytes on its input and
//! nothing else: no environment, no name of a file, no folder. It is killed at the end of its
//! time, and only a bounded answer is read.

use std::io::{Read as _, Write as _};
use std::os::unix::process::ExitStatusExt as _;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

/// What bounds one hand-over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChildLimits {
    /// The most bytes of the file.
    pub input: usize,
    /// The most bytes of the answer.
    pub output: u64,
    /// The longest time of the process.
    pub time: Duration,
}

/// Why there is no answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum HandFault {
    /// The file is larger than allowed; no process was started.
    #[error("the file is too large")]
    TooLarge,
    /// The process cannot be started.
    #[error("the reader cannot be started")]
    Start,
    /// The process did not end in time and was killed.
    #[error("the reader did not end in time")]
    Time,
    /// The process ended without success, with this signal if one ended it.
    #[error("the reader ended without an answer")]
    Ended(Option<i32>),
    /// The answer is longer than allowed.
    #[error("the answer of the reader is too long")]
    Output,
}

/// Hands `file` to one process of `program` and returns what it answers.
///
/// # Errors
/// See [`HandFault`].
#[expect(
    clippy::disallowed_types,
    reason = "the one place that starts a process: a reader of foreign files (ARC-089)"
)]
pub fn hand(
    program: &Path,
    arguments: &[&str],
    file: &[u8],
    limits: ChildLimits,
) -> Result<Vec<u8>, HandFault> {
    if file.len() > limits.input {
        return Err(HandFault::TooLarge);
    }
    let mut child = Command::new(program)
        .args(arguments)
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| HandFault::Start)?;
    let (Some(mut input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
        drop(child.kill());
        return Err(HandFault::Start);
    };
    let (sent, answered) = mpsc::sync_channel(1);
    let most = limits.output.saturating_add(1);
    let answer = std::thread::scope(|scope| {
        // A reader that does not take its input must not hold the caller.
        scope.spawn(move || drop(input.write_all(file)));
        scope.spawn(move || {
            let mut answer = Vec::new();
            let read = output.take(most).read_to_end(&mut answer);
            drop(mpsc::SyncSender::send(&sent, read.map(|_| answer)));
        });
        let answer = answered.recv_timeout(limits.time);
        // The end of the process closes both pipes, so that both threads end.
        if !matches!(&answer, Ok(Ok(bytes)) if u64::try_from(bytes.len()).is_ok_and(|length| length <= limits.output))
        {
            drop(child.kill());
        }
        answer
    });
    let status = child.wait().map_err(|_| HandFault::Start)?;
    let answer = match answer {
        Ok(Ok(answer)) => answer,
        Ok(Err(_)) => return Err(HandFault::Ended(status.signal())),
        Err(_) => return Err(HandFault::Time),
    };
    if u64::try_from(answer.len()).map_or(true, |length| length > limits.output) {
        return Err(HandFault::Output);
    }
    if !status.success() {
        return Err(HandFault::Ended(status.signal()));
    }
    Ok(answer)
}
