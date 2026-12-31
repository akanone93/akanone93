// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The way from one module of a program to another one in the same program (ADR W-0036). No
//! program opens a connection to itself, so the call goes through memory to the server of the
//! other module. That server handles it like every other call: the module map, the purposes,
//! the stop orders, the limits and the records are the same (`ARC-009`).

use tokio::io::DuplexStream;
use tokio::sync::mpsc;

/// Bytes on their way in one direction.
const ROOM: usize = 64 * 1024;
/// Calls that wait to be accepted.
const WAITING: usize = 32;

/// The end of the module that calls. It exists only in the memory of the program.
#[derive(Clone, Debug)]
pub struct Inside(mpsc::Sender<DuplexStream>);

/// The end of the server of the module that is called.
#[derive(Debug)]
pub struct Opened(mpsc::Receiver<DuplexStream>);

/// The two ends of a way inside this program.
#[must_use]
pub fn way() -> (Inside, Opened) {
    let (sender, receiver) = mpsc::channel(WAITING);
    (Inside(sender), Opened(receiver))
}

impl Inside {
    /// A new connection; nothing if nobody serves or too many wait.
    pub(crate) fn connect(&self) -> Option<DuplexStream> {
        let (own, other) = tokio::io::duplex(ROOM);
        self.0.try_send(other).ok()?;
        Some(own)
    }
}

impl Opened {
    /// The next connection. Without a module that calls it never comes.
    pub(crate) async fn next(&mut self) -> DuplexStream {
        match self.0.recv().await {
            Some(stream) => stream,
            None => std::future::pending().await,
        }
    }
}
