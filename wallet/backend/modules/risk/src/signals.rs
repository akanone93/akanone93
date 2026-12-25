// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The signals of `risk.md` §16 and the intake of what other modules tell (§4.3).

use kit_db::{At, Tx};
use kit_money::Instant;

use crate::fault::Fault;
use crate::queries::{AddEntry, SetFeed, SetMark, TakeOut};

const H: i64 = 3_600;
const D: i64 = 86_400;

/// Signal, stored code, measure and windows in seconds.
const SIGNALS: &[(&str, &str, &str, &[i64])] = &[
    ("out_count", "out", "count", &[600, H, D, 7 * D, 90 * D]),
    ("out_sum", "out", "sum", &[600, H, D, 7 * D, 90 * D]),
    ("out_new_payees", "out_new_payees", "distinct", &[D, 7 * D]),
    ("in_count", "in", "count", &[H, D, 7 * D]),
    ("in_sum", "in", "sum", &[H, D, 7 * D]),
    ("in_payers", "in", "distinct", &[D, 7 * D]),
    ("payee_reports", "payee_reports", "distinct", &[90 * D]),
    ("near_approval_count", "near_approval", "count", &[H]),
    ("cash_count", "cash", "count", &[D, 7 * D]),
    ("cash_sum", "cash", "sum", &[D, 7 * D]),
    ("cash_near_count", "cash_near", "count", &[7 * D]),
    ("cash_outlets", "cash_outlets", "distinct", &[D]),
    ("sign_in_failures", "sign_in_failures", "count", &[H, D]),
    ("device_parties", "device_parties", "distinct", &[D, 90 * D]),
    (
        "device_applications",
        "device_applications",
        "count",
        &[D, 30 * D],
    ),
    ("failed_codes", "failed_codes", "count", &[H, D]),
];

/// Signals that are kept for the device and for the payee; all others for the owner of money.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Per {
    Owner,
    Device,
    Payee,
    Outlet,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Signal {
    pub(crate) code: &'static str,
    pub(crate) measure: &'static str,
    pub(crate) seconds: i64,
    pub(crate) per: Per,
}

/// The signal of a field such as `out_sum@24h`; nothing for an unknown name or window.
pub(crate) fn signal(field: &str) -> Option<Signal> {
    let (name, window) = field.split_once('@')?;
    let seconds = match window {
        "10min" => 600,
        "1h" => H,
        "24h" => D,
        "7d" => 7 * D,
        "30d" => 30 * D,
        "90d" => 90 * D,
        _ => return None,
    };
    let (_, code, measure, windows) = SIGNALS.iter().find(|s| s.0 == name)?;
    let per = match *code {
        "sign_in_failures" | "device_parties" | "device_applications" => Per::Device,
        "payee_reports" => Per::Payee,
        "failed_codes" => Per::Outlet,
        _ => Per::Owner,
    };
    windows.contains(&seconds).then_some(Signal {
        code,
        measure,
        seconds,
        per,
    })
}

/// One thing that happened, as the program that receives the events of other modules tells it.
#[derive(Debug, Clone, Copy)]
pub enum Observation<'a> {
    /// An act for a signal. The source is the movement ID or the event ID: it counts once.
    Act {
        /// Movement or event.
        source: &'a str,
        /// The stored code of the signal, for example `in` or `sign_in_failures`.
        code: &'a str,
        /// Party, device, payee or outlet.
        key: &'a str,
        /// The time of the event.
        at: Instant,
        /// In the currency of the institution; 0 where nothing is summed.
        amount: i64,
        /// For the number of different values; empty otherwise.
        value: &'a str,
    },
    /// A movement ended as failed, refused, cancelled or expired.
    TakenBack {
        /// The movement.
        source: &'a str,
    },
    /// A fact about a party, for example `registered`, `security`, `paid:<payee>`.
    Mark {
        /// The party.
        party: &'a str,
        /// The name of the fact.
        name: &'a str,
        /// The time of the event.
        at: Instant,
        /// A code, for example the kind of a security event.
        detail: &'a str,
        /// Whether the first time counts and not the latest.
        first: bool,
    },
    /// Every event up to this moment has been told.
    FedUpTo(Instant),
}

/// Stores one observation in the transaction of the caller; a repeat changes nothing.
pub(crate) async fn observe(tx: &mut Tx<'_>, seen: Observation<'_>) -> Result<(), Fault> {
    match seen {
        Observation::Act {
            source,
            code,
            key,
            at,
            amount,
            value,
        } => {
            if !SIGNALS.iter().any(|s| s.1 == code) || amount < 0 {
                return Err(Fault::invalid("signal"));
            }
            let params = (source, code, key, Some(At(at)), amount, value);
            tx.optional::<AddEntry>(params).await?;
        }
        Observation::TakenBack { source } => {
            tx.optional::<TakeOut>((source,)).await?;
        }
        Observation::Mark {
            party,
            name,
            at,
            detail,
            first,
        } => {
            tx.optional::<SetMark>((party, name, At(at), detail, first))
                .await?;
        }
        Observation::FedUpTo(at) => {
            tx.run::<SetFeed>((At(at),)).await?;
        }
    }
    Ok(())
}
