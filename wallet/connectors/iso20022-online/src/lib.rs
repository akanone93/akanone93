// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The connector `iso20022-online`: a `payment_network` that speaks ISO 20022 in calls.
//! `pacs.008` goes out, `pacs.002` comes back, `pacs.028` asks. It is made of pure functions: no
//! network, no file, no clock, no state (connector contract §13.4).

mod callback;
mod codes;
mod send;

use kit_connector::{Callback, Enquiry, Manifest, OperationDecl, Places};

pub use callback::{Finality, payment_received, payment_returned, status_changed};
pub use codes::{BUSY, REFUSALS};
pub use send::{PLACES, Payment, SendPayment, Settled};

/// What this program says about itself (contract §7). The fields that only an institution knows
/// stand in its document.
pub const MANIFEST: Manifest = Manifest {
    name: "iso20022-online",
    version: env!("CARGO_PKG_VERSION"),
    build_id: "00",
    contract_version: "1.0",
    types: &["payment_network"],
    simulator: false,
    operations: &[OperationDecl {
        name: "SendPayment",
        value: true,
        effect: true,
        timeout_ms: 20_000,
        not_found_after_ms: 120_000,
        kept_for_ms: 86_400_000,
        enquiry: Enquiry::Supported,
        per_minute: 600,
        minute_amounts: &[],
        largest_amounts: &[],
        places: Some(PLACES_OF),
        fixed: &[],
        absent: &[],
    }],
    refusals: REFUSALS,
    busy: BUSY,
    server_error_means_not_executed: false,
    settings: &[],
    callbacks: &[
        Callback {
            name: "PaymentReceived",
            answer_within_ms: Some(5_000),
        },
        Callback {
            name: "PaymentStatusChanged",
            answer_within_ms: None,
        },
    ],
    files: &[],
    features: &[],
    transliteration: &[],
};

const PLACES_OF: Places = PLACES;
