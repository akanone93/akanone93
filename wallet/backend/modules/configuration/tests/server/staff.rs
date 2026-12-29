// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Keys of the test signers, made in memory, and a `staff` that signs with them.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use aws_lc_rs::signature::{Ed25519KeyPair, KeyPair};
use configuration::sign::{
    Cell, Changes, KeyList, Outcome, Pending, Proposal, Signature, Subject, Trust, Unreachable,
};
use kit_ids::{CellId, Instant, StaffChangeId};

use crate::{NOW, SIGNER_1, SIGNER_2};

const INSTITUTION: &str = "ins_01m8qedc00e008000000000001";

fn pair(seed: u8) -> Ed25519KeyPair {
    Ed25519KeyPair::from_seed_unchecked(&[seed; 32]).unwrap()
}

fn seed_of(signer: &str) -> u8 {
    signer.bytes().last().unwrap()
}

pub(crate) fn cell(environment: &str) -> Cell {
    Cell {
        id: CellId::parse("cel_01m8qedc00e008000000000001").unwrap(),
        institution: INSTITUTION.to_owned(),
        environment: environment.to_owned(),
    }
}

pub(crate) fn trust_with(environment: &str, wait: Duration) -> Arc<dyn Trust> {
    let keys = [SIGNER_1, SIGNER_2, crate::AUTHOR]
        .map(|s| {
            let public = pair(seed_of(s)).public_key().as_ref().to_vec();
            ((s.to_owned(), "key1".to_owned()), public)
        })
        .into_iter()
        .collect();
    Arc::new(KeyList {
        cell: cell(environment),
        keys,
        release_line: pair(99).public_key().as_ref().to_vec(),
        loosen_wait: wait,
    })
}

pub(crate) fn trust() -> Arc<dyn Trust> {
    trust_with("test", Duration::ZERO)
}

/// A signature of a person with the key of a seed.
pub(crate) fn sign(content: &Subject, environment: &str, signer: &str, seed: u8) -> Signature {
    let signed_at = Instant::parse(NOW).unwrap();
    let message = content.message(&cell(environment), signer, signed_at);
    Signature {
        signer: signer.to_owned(),
        key_id: "key1".to_owned(),
        bytes: pair(seed).sign(&message).as_ref().to_vec(),
        signed_at,
    }
}

/// What the fake answers when it is asked about a change.
#[derive(Clone)]
pub(crate) enum Mode {
    /// Signed by these persons, each with the key of this seed.
    Sign(Vec<(String, u8)>),
    Ended,
    /// Nobody has signed yet.
    Wait,
    Down,
}

pub(crate) struct Staff {
    pub(crate) mode: Mutex<Mode>,
    changes: Mutex<BTreeMap<StaffChangeId, Proposal>>,
}

impl Staff {
    pub(crate) fn new() -> Arc<Self> {
        let both = [SIGNER_1, SIGNER_2].map(|s| (s.to_owned(), seed_of(s)));
        Arc::new(Self {
            mode: Mutex::new(Mode::Sign(both.to_vec())),
            changes: Mutex::new(BTreeMap::new()),
        })
    }

    pub(crate) fn set(&self, mode: Mode) {
        *self.mode.lock().unwrap() = mode;
    }
}

impl Changes for Staff {
    fn prepare(&self, proposal: Proposal) -> Pending<'_, StaffChangeId> {
        Box::pin(std::future::ready(match &*self.mode.lock().unwrap() {
            Mode::Down => Err(Unreachable),
            _ => {
                let mut changes = self.changes.lock().unwrap();
                let id = format!("chg_01m8qedc00e0080000000000{:02}", changes.len() + 1);
                let id = StaffChangeId::parse(&id).unwrap();
                changes.insert(id, proposal);
                Ok(id)
            }
        }))
    }

    fn outcome(&self, change: StaffChangeId) -> Pending<'_, Outcome> {
        Box::pin(std::future::ready(match &*self.mode.lock().unwrap() {
            Mode::Down => Err(Unreachable),
            Mode::Ended => Ok(Outcome::Ended),
            Mode::Wait => Ok(Outcome::Open),
            Mode::Sign(signers) => {
                let changes = self.changes.lock().unwrap();
                let content = &changes.get(&change).unwrap().content;
                let all = signers.iter().map(|(s, k)| sign(content, "test", s, *k));
                Ok(Outcome::Signed(all.collect()))
            }
        }))
    }
}
