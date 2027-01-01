// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A call to another part: TLS 1.3 with the certificate of now on both sides, one connection
//! for one call, so that an exchanged or withdrawn certificate counts at the next one.

use std::net::SocketAddr;
use std::sync::Arc;

use kit_flow::{Boundaries, Boundary, Moment};
use kit_request::{Home, Part};
use kit_wire::call::{self as wire, Place, Steps, exchange};

use crate::inside::Inside;
use crate::tls::{CertificateSource, Time};

/// The program that is called.
#[derive(Clone)]
pub struct Target {
    /// Its name in the cell.
    pub part: Part,
    /// Where it listens.
    pub address: SocketAddr,
    /// The full name of its service.
    pub service: &'static str,
    /// Where the caller can stop; a test is told of each place (`VER-050`).
    pub boundaries: Boundaries,
}

pub use kit_wire::call::{Answer, CallFault, Request};

impl Target {
    fn place(&self) -> Place<'_> {
        Place {
            part: self.part,
            address: self.address,
            service: self.service,
        }
    }

    fn reach(&self, step: &'static str) {
        let boundary = Boundary::new("program.Call", step, Moment::BeforeSending);
        self.boundaries.step_boundary(boundary);
    }
}

/// Sends one request to a module of this program. The part and the address of the target do not
/// count.
///
/// # Errors
/// See [`CallFault`].
pub async fn call_inside(
    inside: &Inside,
    target: &Target,
    request: Request<'_>,
) -> Result<Answer, CallFault> {
    let connect = async {
        target.reach("connect");
        inside.connect().ok_or(CallFault::NotSent)
    };
    let reached = |step| target.reach(step);
    exchange(connect, target.place(), request, Steps(&reached)).await
}

/// Sends one request.
///
/// # Errors
/// See [`CallFault`].
pub async fn call(
    source: Arc<dyn CertificateSource>,
    home: Home,
    target: &Target,
    request: Request<'_>,
    time: Time,
) -> Result<Answer, CallFault> {
    let steps = |step| target.reach(step);
    wire::call(source, home, target.place(), request, time, Steps(&steps)).await
}
