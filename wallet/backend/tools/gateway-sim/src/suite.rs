// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The contract suite (`PLT-060`, `VER-112`), written against [`Gateway`] so that it also runs
//! against the real platform of the pinned version. It covers what this part has built:
//! assertion, sealed calls and second address.

use api::{Arrival, Request};
use kit_contract::Operation;
use kit_errors::GeneralError;

use crate::bank::{Bank, NOW, at};
use crate::platform::Gateway;

const LEVELS: [&str; 4] = ["AL0", "AL1", "AL2", "AL3"];
/// The path at which the gateway passes a sealed call on.
pub const PATH: &str = "/wallet/call";

/// The request of a sealed call.
#[must_use]
pub const fn request(body: &[u8]) -> Request<'_> {
    Request {
        method: "POST",
        path: PATH,
        body,
    }
}

/// Runs the suite for an operation that only reads and needs `AL2`. Returns what was not as it
/// has to be.
pub async fn run<G: Gateway + Clone>(
    platform: &G,
    operations: &[&'static Operation],
    reading: &str,
) -> Vec<String> {
    let bank = Bank::new();
    let api = bank.api(platform, operations, bank.config(platform));
    let document = bank.document(&api, &[], NOW);
    let mut findings = Vec::new();
    for (index, level) in (0_u64..).zip(LEVELS) {
        let enough = level >= "AL2";
        let cases: [(&str, i64, bool, bool); 4] = [
            ("valid", NOW, false, enough),
            ("expired", NOW.saturating_add(91_000), false, false),
            ("altered", NOW, true, false),
            ("replayed", NOW, false, false),
        ];
        let mut first = None;
        for (number, (name, now, alter, accepted)) in (0_u64..).zip(cases) {
            let nonce = index.saturating_mul(10).saturating_add(number);
            let mut make = bank.make(reading, nonce);
            make.made = now;
            let (body, _) = bank.call(&document, &make);
            let asked = platform.assertion(level, request(&body), at(NOW));
            let Some(mut assertion) = asked else {
                findings.push(format!("{level} {name}: no assertion"));
                continue;
            };
            if alter {
                assertion.insert(assertion.len().div_euclid(2), 'A');
            }
            let (mut token, mut sent) = (assertion, body);
            if name == "valid" {
                first = Some((token.clone(), sent.clone()));
            } else if name == "replayed" {
                (token, sent) = first.clone().unwrap_or_default();
            }
            let arrival = Arrival::Gateway {
                assertion: &token,
                request: request(&sent),
            };
            let found = api.decide(arrival, at(now)).await;
            let right = match &found {
                Ok(forward) => accepted && !forward.reduced_caps,
                Err(refused) if name == "valid" => {
                    !accepted && refused.code == GeneralError::AssuranceTooLow
                }
                Err(_) => !accepted,
            };
            if !right {
                findings.push(format!("{level} {name}: {:?}", found.err().map(|r| r.code)));
            }
        }
    }
    findings
}
