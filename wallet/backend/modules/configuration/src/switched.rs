// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a part holds of the emergency switches (CFG-044, 047). A stop is always believed. A
//! feature that is off comes on again only with two signatures of this cell over the number of
//! that stop, and a number never goes back.

use std::collections::{BTreeMap, BTreeSet};

use kit_db::Query;
use kit_ids::Instant;

use crate::queries::{SwitchSignatures, SwitchStates};
use crate::sign::{Clearing, Signature, Subject, Trust, signed_for};

/// The highest number of a stop that this program has seen, and whether the feature is off.
#[derive(Clone, Copy, Default)]
struct Held {
    number: i64,
    off: bool,
}

/// The switches by feature.
#[derive(Default)]
pub(crate) struct Switchboard(BTreeMap<String, Held>);

pub(crate) type StateRow = <SwitchStates as Query>::Row;
pub(crate) type SignatureRow = <SwitchSignatures as Query>::Row;

impl Switchboard {
    pub(crate) fn off(&self, feature: &str) -> bool {
        self.0.get(feature).is_some_and(|held| held.off)
    }

    /// Takes the stored switches. A row that is gone leaves what is held. Returns the first
    /// feature that is stored as cleared and is not believed.
    pub(crate) fn take_in(
        &mut self,
        trust: &dyn Trust,
        states: Vec<StateRow>,
        signatures: Vec<SignatureRow>,
    ) -> Option<String> {
        let mut of: BTreeMap<String, Vec<Signature>> = BTreeMap::new();
        for (name, signer, key_id, bytes, at) in signatures {
            if let Ok(signed_at) = Instant::parse(&at) {
                of.entry(name).or_default().push(Signature {
                    signer,
                    key_id,
                    bytes,
                    signed_at,
                });
            }
        }
        let mut refused = None;
        for (name, stopped, number, asked_at, asked_by) in states {
            let known = self.0.get(&name).map_or(0, |held| held.number);
            let clearing = asked_at.and_then(|at| Instant::parse(&at).ok());
            let cleared = !stopped
                && number >= known
                && clearing.zip(asked_by).is_some_and(|(asked_at, asker)| {
                    let subject = Subject::Clearing(Clearing {
                        feature: name.clone(),
                        number,
                        asked_at,
                    });
                    let excluded = BTreeSet::from([asker.as_str()]);
                    let signatures = of.get(&name).map_or(&[][..], Vec::as_slice);
                    signed_for(trust, trust.cell(), &subject, &excluded, signatures)
                });
            if !stopped && !cleared && refused.is_none() {
                refused = Some(name.clone());
            }
            let held = Held {
                number: number.max(known),
                off: !cleared,
            };
            self.0.insert(name, held);
        }
        refused
    }
}
