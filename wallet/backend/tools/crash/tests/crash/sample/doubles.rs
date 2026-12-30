// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The guard, the PIN service, the connector, the key service and the receiver of events, each
//! with a memory of what it did. They live in the test, so a kill does not touch them.

use std::collections::{BTreeMap, BTreeSet};

use crate::judge::Service;

#[derive(Default)]
pub(crate) struct Memory {
    /// PINs that were checked.
    pub(crate) pins: u32,
    /// Permits of the guard: the amount of each number.
    pub(crate) permits: BTreeMap<String, i64>,
    /// Requests that reached the connector: the amount of each number. A number that comes
    /// again is no second effect.
    pub(crate) sent: BTreeMap<String, i64>,
    /// Events that were delivered, without repeats.
    pub(crate) events: BTreeSet<String>,
    /// Requests that no permit of the same amount covers (N-16).
    pub(crate) unpermitted: Vec<String>,
    /// The connector refuses what it receives.
    pub(crate) refusing: bool,
}

impl Memory {
    /// One request of the program, for example `connector send n-k1 300`.
    pub(crate) fn serve(&mut self, lost: Option<Service>, request: &str) -> String {
        let words: Vec<&str> = request.split(' ').collect();
        let service = match words[0] {
            "guard" => Some(Service::Guard),
            "connector" => Some(Service::Connector),
            "keys" => Some(Service::Keys),
            "pin" => Some(Service::Pin),
            _ => None,
        };
        if lost.is_some() && lost == service {
            // What was asked of a lost service may still have happened: its answer is gone.
            if words[0] == "connector" && words[1] == "send" {
                self.send(words[2], words[3].parse().unwrap());
            }
            return "lost".to_owned();
        }
        match (words[0], words[1]) {
            ("pin", "check") => {
                self.pins += 1;
                "ok".to_owned()
            }
            ("keys", "sign") => format!("ok signature-{}", words[2]),
            ("guard", "permit") => {
                let amount = words[3].parse().unwrap();
                let held = *self.permits.entry(words[2].to_owned()).or_insert(amount);
                let answer = if held == amount { "ok" } else { "no" };
                answer.to_owned()
            }
            ("connector", "send") => {
                self.send(words[2], words[3].parse().unwrap());
                "ok".to_owned()
            }
            ("connector", "status") => {
                let answer = match self.sent.contains_key(words[2]) {
                    false => "ok never",
                    true if self.refusing => "ok refused",
                    true => "ok done",
                };
                answer.to_owned()
            }
            ("events", "tell") => {
                self.events.insert(format!("{} {}", words[2], words[3]));
                "ok".to_owned()
            }
            _ => panic!("unknown request {request}"),
        }
    }

    fn send(&mut self, number: &str, amount: i64) {
        if self.permits.get(number) != Some(&amount) {
            self.unpermitted.push(number.to_owned());
        }
        self.sent.insert(number.to_owned(), amount);
    }
}
