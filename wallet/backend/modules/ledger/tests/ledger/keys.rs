// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A chain key and a watch of the test, which can be switched off.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use aws_lc_rs::hmac;
use ledger::{ChainKey, ChainSignature, Pending, RootStatement, Unavailable, Watch};

pub(crate) struct TestKey {
    name: &'static str,
    pub(crate) down: AtomicBool,
}

impl TestKey {
    pub(crate) fn new(name: &'static str) -> Self {
        let down = AtomicBool::new(false);
        Self { name, down }
    }

    fn sign_with(name: &str, root: &[u8]) -> Vec<u8> {
        let key = hmac::Key::new(hmac::HMAC_SHA512, name.as_bytes());
        hmac::sign(&key, root).as_ref().to_vec()
    }

    fn up(&self) -> Result<(), Unavailable> {
        (!self.down.load(Ordering::SeqCst))
            .then_some(())
            .ok_or(Unavailable)
    }
}

impl ChainKey for TestKey {
    fn sign<'a>(&'a self, root: &'a [u8; 32]) -> Pending<'a, Result<ChainSignature, Unavailable>> {
        Box::pin(async move {
            self.up()?;
            Ok(ChainSignature {
                key_name: self.name.to_owned(),
                bytes: Self::sign_with(self.name, root),
            })
        })
    }

    fn verify<'a>(
        &'a self,
        key_name: &'a str,
        root: &'a [u8; 32],
        signature: &'a [u8],
    ) -> Pending<'a, Result<bool, Unavailable>> {
        Box::pin(async move {
            self.up()?;
            Ok(key_name == self.name && Self::sign_with(self.name, root) == signature)
        })
    }
}

#[derive(Default)]
pub(crate) struct TestWatch {
    pub(crate) seen: Mutex<Vec<RootStatement>>,
    pub(crate) down: AtomicBool,
}

impl Watch for TestWatch {
    fn hand<'a>(&'a self, statement: &'a RootStatement) -> Pending<'a, Result<(), Unavailable>> {
        Box::pin(async move {
            if self.down.load(Ordering::SeqCst) {
                return Err(Unavailable);
            }
            self.seen.lock().unwrap().push(statement.clone());
            Ok(())
        })
    }
}
