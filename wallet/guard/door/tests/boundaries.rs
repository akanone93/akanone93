// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A call that is stopped at each of its boundaries and repeated with the same key.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::disallowed_methods,
    clippy::unused_async_trait_impl,
    reason = "tests may stop"
)]

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[path = "support/pki.rs"]
mod pki;

use pki::Pki;
use wallet_door::json::{Fields, Value};
use wallet_door::{Boundaries, Door, Fault, Limits, Moment, Watch, post, post_at, serve};

const SERVER: &str = "spiffe://cell.test/server";
const CALLER: &str = "spiffe://cell.test/caller";

/// Takes each key once, as a part that is asked with an effect must.
#[derive(Default)]
struct Once(Mutex<BTreeSet<String>>);

impl Door for Once {
    fn service(&self) -> &'static str {
        "/wallet.v1.Test/"
    }
    fn table(&self) -> &'static [(&'static str, &'static [&'static str])] {
        &[("Do", &["caller"])]
    }
    fn identity(&self, part: &str) -> String {
        format!("spiffe://cell.test/{part}")
    }
    async fn call(
        &self,
        _: &'static str,
        _: &str,
        key: Option<&str>,
        _: Fields,
    ) -> Result<Value, Fault> {
        let key = key.ok_or_else(Fault::invalid)?;
        self.0.lock().unwrap().insert(key.to_owned());
        Ok(Value::Object(Vec::new()))
    }
    async fn ready(&self) -> bool {
        true
    }
}

struct StopAt(Moment);

impl Watch for StopAt {
    fn reached(&self, moment: Moment) {
        assert!(moment != self.0, "stopped");
    }
}

// Verifies: VER-050.
#[tokio::test(flavor = "multi_thread")]
async fn a_call_stopped_at_each_boundary_is_repeated_with_one_effect() {
    let pki = Pki::new();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let local = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let door = Arc::new(Once::default());
    tokio::spawn(serve(
        door.clone(),
        pki.part(SERVER),
        listener,
        local,
        Limits::default(),
        std::future::pending(),
    ));
    let files = pki.part(CALLER);
    let time = Duration::from_secs(10);
    let moments = [
        Moment::BeforeConnecting,
        Moment::BeforeSending,
        Moment::BeforeStoring,
    ];
    for (nth, moment) in moments.into_iter().enumerate() {
        let key = format!("key-{nth}");
        let stopped = {
            let (files, key) = (files.clone(), key.clone());
            tokio::spawn(async move {
                let boundaries = Boundaries::watched(Arc::new(StopAt(moment)));
                let call = ("/wallet.v1.Test/Do", Some(key.as_str()));
                let to = (address, SERVER.to_owned());
                post_at(&boundaries, &files, to, call, "{}".to_owned(), time).await
            })
        };
        assert!(stopped.await.is_err(), "{moment:?} was not reached");
        let call = ("/wallet.v1.Test/Do", Some(key.as_str()));
        let to = (address, SERVER.to_owned());
        let answer = post(&files, to, call, "{}".to_owned(), time).await;
        assert_eq!(answer.map(|a| a.0), Some(200), "{moment:?}");
        assert_eq!(door.0.lock().unwrap().len(), nth + 1, "{moment:?}");
    }
}
