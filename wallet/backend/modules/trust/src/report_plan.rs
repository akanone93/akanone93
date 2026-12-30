// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Which steps a report has (trust.md §17).

use kit_db::RowId;
use serde_json::{Value, json};

use crate::report_ports::{PaymentFacts, Receiver};
use crate::{TrustReportKind, TrustStopReason};

/// The step is about the report itself.
pub(crate) const WHOLE: [u8; 16] = [0; 16];

/// Whether the emergency stop starts at once, and with which reason.
pub(crate) const fn stops(kind: TrustReportKind) -> Option<TrustStopReason> {
    match kind {
        TrustReportKind::NotMe => Some(TrustStopReason::PaymentUnknown),
        TrustReportKind::PhoneStolen => Some(TrustStopReason::PhoneLost),
        TrustReportKind::RemoteAccess => Some(TrustStopReason::Other),
        _ => None,
    }
}

const fn offered(kind: TrustReportKind) -> &'static [&'static str] {
    match kind {
        TrustReportKind::NotMe => &["remove_phone", "new_pin", "replace_card"],
        TrustReportKind::Tricked => &["emergency_stop", "waiting_time"],
        TrustReportKind::SecretTold => &["new_pin", "freeze_cards", "emergency_stop"],
        TrustReportKind::PhoneStolen => &["recovery", "new_number"],
        TrustReportKind::RemoteAccess => &["remove_phone", "new_pin"],
        TrustReportKind::FalseShop => &["block_shop"],
        TrustReportKind::OutletOrStaff => &["emergency_stop"],
        TrustReportKind::SuspiciousContact => &[],
    }
}

/// One step as it is saved.
pub(crate) fn step(step: &str, target: &[u8; 16], state: &str, reason: Option<&str>) -> Value {
    let target = format!("{:032x}", u128::from_be_bytes(*target));
    json!({"step": step, "target": target, "state": state, "reason": reason})
}

/// The steps of the payments: one dispute for each, a recall and a notice for money that left
/// the institution, and for a fraudster the block of the receiver.
pub(crate) fn of_payments(kind: TrustReportKind, payments: &[(RowId, PaymentFacts)]) -> Vec<Value> {
    let mut steps = Vec::new();
    for (movement, facts) in payments {
        let target = movement.as_bytes();
        steps.push(step("dispute", target, "repeating", None));
        match facts.receiver {
            Some(Receiver::Outside(_)) => {
                steps.push(step("recall", target, "repeating", None));
                steps.push(step("notice", target, "repeating", None));
            }
            Some(Receiver::Inside { .. }) if kind == TrustReportKind::Tricked => {
                steps.push(step("payee_block", target, "repeating", None));
            }
            _ => {}
        }
    }
    steps
}

/// The steps of a new report without the stop. A caller whom staff have not proved gets the
/// case and nothing else that acts (`TRS-060`).
pub(crate) fn steps(
    kind: TrustReportKind,
    payments: &[(RowId, PaymentFacts)],
    proved: bool,
) -> Vec<Value> {
    let mut steps = vec![step("case", &WHOLE, "repeating", None)];
    let mut at_once: Vec<&str> = Vec::new();
    match kind {
        TrustReportKind::SecretTold => at_once.extend(["sessions", "payer_code"]),
        TrustReportKind::PhoneStolen => at_once.push("phone_block"),
        _ => {}
    }
    let (state, reason) = if proved {
        ("repeating", None)
    } else {
        ("not_possible", Some("caller_not_proved"))
    };
    steps.extend(at_once.iter().map(|s| step(s, &WHOLE, state, reason)));
    steps.extend(of_payments(kind, payments));
    let offers = offered(kind).iter();
    steps.extend(offers.map(|s| step(s, &WHOLE, "offered", None)));
    steps
}
