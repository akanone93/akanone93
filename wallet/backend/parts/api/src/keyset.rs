// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The published key set of the platform (`PLT-003`): kept at most 1 h, and asked again for an
//! unknown key ID at most once a minute.

use std::collections::BTreeMap;
use std::future::Future;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use kit_ids::Instant;
use serde_json::Value;

use crate::b64;

/// How long a read key set is used.
pub const KEPT: Duration = Duration::from_secs(3600);
/// The shortest time between two reads.
pub const ASK_GAP: Duration = Duration::from_secs(60);
/// How long one read may take.
const PATIENCE: Duration = Duration::from_secs(5);
/// The longest set that is read, and the most keys in it.
const LONGEST: usize = 64 * 1024;
const MOST: usize = 32;

/// The published address of the platform's key set of one class of environment.
pub trait PublishedKeys: Send + Sync {
    /// The set as published; nothing if it cannot be read.
    fn fetch(&self) -> impl Future<Output = Option<Vec<u8>>> + Send;
}

#[derive(Default)]
struct Read {
    keys: BTreeMap<String, Vec<u8>>,
    at: Option<i64>,
}

/// The kept set.
pub(crate) struct KeySet<P> {
    source: P,
    read: Mutex<Read>,
    /// When the address was last asked; held while it is asked.
    asked: tokio::sync::Mutex<Option<i64>>,
}

fn within(since: i64, now: i64, span: Duration) -> bool {
    let span = i64::try_from(span.as_millis()).unwrap_or(i64::MAX);
    now.checked_sub(since).is_some_and(|age| age < span)
}

/// A key of the set that may check an assertion: P-256, for signatures with ES256.
fn usable(key: &Value) -> Option<(String, Vec<u8>)> {
    let text = |name: &str| key.get(name).and_then(Value::as_str);
    let fits = text("kty") == Some("EC")
        && text("crv") == Some("P-256")
        && text("alg") == Some("ES256")
        && text("use") == Some("sig");
    let coordinate = |name| b64::decode(text(name)?).filter(|bytes| bytes.len() == 32);
    let public = [vec![4], coordinate("x")?, coordinate("y")?].concat();
    fits.then(|| text("kid").map(|kid| (kid.to_owned(), public)))?
}

fn parse(bytes: &[u8]) -> Option<BTreeMap<String, Vec<u8>>> {
    if bytes.len() > LONGEST {
        return None;
    }
    let set: Value = serde_json::from_slice(bytes).ok()?;
    let keys = set.get("keys")?.as_array()?;
    (keys.len() <= MOST).then(|| keys.iter().filter_map(usable).collect())
}

impl<P: PublishedKeys> KeySet<P> {
    pub(crate) fn new(source: P) -> Self {
        Self {
            source,
            read: Mutex::default(),
            asked: tokio::sync::Mutex::new(None),
        }
    }

    fn kept(&self, kid: &str, now: i64) -> Option<Vec<u8>> {
        let read = self.read.lock().unwrap_or_else(PoisonError::into_inner);
        let fresh = read.at.is_some_and(|at| within(at, now, KEPT));
        fresh.then(|| read.keys.get(kid).cloned())?
    }

    /// The public key with this ID, 65 bytes.
    pub(crate) async fn key(&self, kid: &str, now: Instant) -> Option<Vec<u8>> {
        let now = now.unix_millis();
        if let Some(key) = self.kept(kid, now) {
            return Some(key);
        }
        let mut asked = self.asked.lock().await;
        if let Some(key) = self.kept(kid, now) {
            return Some(key);
        }
        if asked.is_some_and(|at| within(at, now, ASK_GAP)) {
            return None;
        }
        *asked = Some(now);
        let answer = tokio::time::timeout(PATIENCE, self.source.fetch()).await;
        let keys = parse(&answer.ok()??)?;
        {
            let mut read = self.read.lock().unwrap_or_else(PoisonError::into_inner);
            *read = Read {
                keys,
                at: Some(now),
            };
        }
        self.kept(kid, now)
    }
}
