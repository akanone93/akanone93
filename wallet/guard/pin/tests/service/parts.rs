// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What stands around the service: the clock, the guard, phones and the parts that sign.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use aws_lc_rs::signature::EcdsaKeyPair;
use proofs::{
    Algorithm, Common, Draft, Env, Hash, Instant, Kind, PartyId, PersonKey, PinWay, Statement,
    Text, Unchecked,
};
use wallet_pin::{Guard, Maker, NoSource, NotConfirmed, PartKey, PinReport, Source};

use crate::keys::{public_of, sign, signer};
use crate::world::{CELL, SERVICE, w};

#[derive(Clone)]
pub struct Clock {
    pub millis: Arc<AtomicU64>,
    pub drawn: Arc<AtomicU64>,
}

impl Clock {
    pub fn now(&self) -> Instant {
        Instant::from_millis(self.millis.load(Ordering::SeqCst)).unwrap()
    }
    pub fn pass(&self, millis: u64) {
        self.millis.fetch_add(millis, Ordering::SeqCst);
    }
    pub fn set(&self, millis: u64) {
        self.millis.store(millis, Ordering::SeqCst);
    }
    pub fn at(&self, offset: u64) -> Instant {
        Instant::from_millis(self.millis.load(Ordering::SeqCst) + offset).unwrap()
    }
    pub fn draw(&self) -> u64 {
        self.drawn.fetch_add(1, Ordering::SeqCst) + 1
    }
}

impl Source for Clock {
    fn now(&self) -> Result<Instant, NoSource> {
        Ok(Self::now(self))
    }
    fn fill(&self, bytes: &mut [u8]) -> Result<(), NoSource> {
        let drawn = self.draw();
        for (place, chunk) in bytes.chunks_mut(32).enumerate() {
            let hash = Hash::of(format!("random {drawn} {place}").as_bytes());
            chunk.copy_from_slice(&hash.as_bytes()[..chunk.len()]);
        }
        Ok(())
    }
}

#[derive(Clone, Default)]
pub struct TestGuard {
    pub silent: Arc<AtomicBool>,
    pub reports: Arc<Mutex<Vec<(PartyId, Instant, PinWay)>>>,
}

impl Guard for TestGuard {
    fn report_pin_set(
        &self,
        report: &PinReport,
    ) -> impl Future<Output = Result<(), NotConfirmed>> + Send {
        let answer = if self.silent.load(Ordering::SeqCst) {
            Err(NotConfirmed)
        } else {
            let entry = (report.party.clone(), report.set_at, report.way);
            self.reports.lock().unwrap().push(entry);
            Ok(())
        };
        std::future::ready(answer)
    }
}

pub struct Phone {
    pub key: EcdsaKeyPair,
    pub public: [u8; 65],
    pub device: Text,
}

impl Phone {
    pub fn new(number: u32) -> Self {
        let key = signer();
        Self {
            public: public_of(&key),
            key,
            device: w(&format!("dev_01jv{number:022}")),
        }
    }
    pub fn thumbprint(&self) -> Hash {
        PersonKey::new(&self.public).unwrap().thumbprint()
    }
    pub fn maker(&self) -> Maker {
        Maker::Phone {
            device: self.device.clone(),
            phone_key: self.thumbprint(),
        }
    }
}

/// A part that signs statements.
pub struct Signer {
    pub kid: &'static str,
    pub issuer: &'static str,
    pub key: EcdsaKeyPair,
}

impl Signer {
    pub fn new(kid: &'static str, issuer: &'static str) -> Self {
        Self {
            kid,
            issuer,
            key: signer(),
        }
    }
    pub fn part_key(&self) -> PartKey {
        PartKey {
            kid: w(self.kid),
            alg: Algorithm::Es256,
            public: public_of(&self.key).to_vec(),
        }
    }
    pub fn statement<T: Kind>(
        &self,
        clock: &Clock,
        jti: &str,
        life: u64,
        body: &T,
    ) -> Statement<Unchecked> {
        let common = Common {
            iss: w(self.issuer),
            aud: vec![w(SERVICE)],
            cell: w(CELL),
            env: Env::Test,
            iat: clock.now(),
            exp: clock.at(life),
            jti: w(jti),
        };
        let draft = Draft::new(Algorithm::Es256, &w(self.kid), &common, body).unwrap();
        let signature = sign(&self.key, draft.bytes());
        draft.sign(&signature).unwrap()
    }
}
