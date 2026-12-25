// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The manifest of the sample.

use kit_connector::{Callback, Enquiry, Manifest, OperationDecl, Places, Setting, SettingKind};

use super::Fault;
use super::ops::kind;

const BUILD: &str = "0909090909090909090909090909090909090909090909090909090909090909";

/// What the external system cannot carry, with what stands for it.
pub(super) const MANIFEST_TRANSLITERATION: &[(char, &str)] = &[('€', "EUR")];

const LIMITS: &[(&str, u64)] = &[
    ("XAF", 1_000_000_000),
    ("ETB", 1_000_000_000),
    ("KWD", 1_000_000_000),
];
const LARGEST: &[(&str, u64)] = &[
    ("XAF", 50_000_000),
    ("ETB", 500_000_000),
    ("KWD", 5_000_000),
];

/// The operations with whether they move money, have an effect, and how they are decided.
const OPERATIONS: [(&str, bool, bool, Enquiry); 14] = [
    ("SendPayment", true, true, Enquiry::Supported),
    ("CollectDebit", true, true, Enquiry::Reversal),
    ("CreateTransfer", true, true, Enquiry::Supported),
    ("GetPayment", false, false, Enquiry::StatementOnly),
    ("CheckPayee", false, false, Enquiry::StatementOnly),
    ("RequestReturn", false, true, Enquiry::Supported),
    ("DeclineRequest", false, true, Enquiry::Supported),
    ("GetStatement", false, false, Enquiry::StatementOnly),
    ("GetBalance", false, false, Enquiry::StatementOnly),
    ("FindCustomer", false, false, Enquiry::StatementOnly),
    ("PlaceHold", false, true, Enquiry::Supported),
    ("ReleaseHold", false, true, Enquiry::Supported),
    ("Send", false, true, Enquiry::Supported),
    ("GetStatus", false, false, Enquiry::StatementOnly),
];

/// The registration of one operation. It lives as long as the process.
fn declared(
    (name, value, effect, enquiry): (&'static str, bool, bool, Enquiry),
    fault: Option<Fault>,
) -> OperationDecl {
    let fixed = vec![("op", name), ("type", kind(name))].leak();
    let places = Places {
        amount: "amt",
        currency: "ccy",
        destination: "to",
        reference: "ref",
    };
    let careless = fault == Some(Fault::ReadingTakesMoney) && name == "GetBalance";
    let early = fault == Some(Fault::EarlyNotFound) && name == "SendPayment";
    OperationDecl {
        name,
        value,
        effect,
        timeout_ms: 20_000,
        not_found_after_ms: if early { 0 } else { 120_000 },
        kept_for_ms: 86_400_000,
        enquiry,
        per_minute: if name == "SendPayment" { 30 } else { 120 },
        minute_amounts: if value { LIMITS } else { &[] },
        largest_amounts: if value { LARGEST } else { &[] },
        places: value.then_some(places),
        fixed,
        absent: if value || careless {
            &[]
        } else {
            &["amt", "ccy", "to"]
        },
    }
}

/// What the sample offers.
#[must_use]
pub fn manifest(fault: Option<Fault>) -> Manifest {
    let operations: Vec<OperationDecl> = OPERATIONS.iter().map(|o| declared(*o, fault)).collect();
    let refusals: &[(&str, &str)] = if fault == Some(Fault::UnknownIsRefused) {
        &[("AC04", "ACCOUNT_CLOSED"), ("ZZ99", "REFUSED")]
    } else {
        &[("AC04", "ACCOUNT_CLOSED"), ("AC01", "ACCOUNT_UNKNOWN")]
    };
    let callback = |name, answer_within_ms| Callback {
        name,
        answer_within_ms,
    };
    Manifest {
        name: "sample-bank",
        version: "1.0.0",
        build_id: BUILD,
        contract_version: "1.0",
        types: &["payment_network", "core_banking", "message_delivery"],
        simulator: true,
        operations: operations.leak(),
        refusals,
        busy: &["BUSY"],
        server_error_means_not_executed: false,
        settings: &[
            Setting {
                name: "participant_code",
                kind: SettingKind::Text(11),
            },
            Setting {
                name: "settlement_account",
                kind: SettingKind::Text(34),
            },
            Setting {
                name: "service",
                kind: SettingKind::Word(&["instant", "batch"]),
            },
        ],
        callbacks: vec![
            callback("PaymentStatusChanged", None),
            callback("PaymentReceived", None),
            callback("PayeeCheckRequested", Some(5_000)),
            callback("DeliveryReported", None),
        ]
        .leak(),
        files: &[
            ("settlement_report", false),
            ("account_statement", false),
            ("payment_file", true),
        ],
        features: &[("holds", "native"), ("reference_in_entries", "yes")],
        transliteration: MANIFEST_TRANSLITERATION,
    }
}
