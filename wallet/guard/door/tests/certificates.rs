// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Which certificate of a caller the door takes: one URI name, no DNS name, an hour at most.
#![expect(
    clippy::disallowed_methods,
    clippy::unused_async_trait_impl,
    reason = "tests may stop"
)]

use std::time::Duration;

#[path = "support/pki.rs"]
mod pki;

use pki::{Pki, now_seconds};
use wallet_door::json::{Fields, Value};
use wallet_door::{Door, Fault, Files, Limits, post, serve};

const SERVER: &str = "spiffe://cell.test/server";
const CALLER: &str = "spiffe://cell.test/caller";

struct Open;

impl Door for Open {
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
        _: Option<&str>,
        _: Fields,
    ) -> Result<Value, Fault> {
        Ok(Value::Object(Vec::new()))
    }
    async fn ready(&self) -> bool {
        true
    }
}

// Verifies: ARC-084.
#[tokio::test(flavor = "multi_thread")]
async fn only_one_uri_name_for_an_hour_at_most_is_taken() {
    let pki = Pki::new();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let local = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(serve(
        std::sync::Arc::new(Open),
        pki.part(SERVER),
        listener,
        local,
        Limits::default(),
        std::future::pending(),
    ));
    let one = format!("URI:{CALLER}");
    let two = format!("URI:{CALLER},URI:{SERVER}");
    let dns = format!("URI:{CALLER},DNS:cell.test");
    let none = "DNS:cell.test".to_owned();
    let ip = format!("URI:{CALLER},IP:10.0.0.1");
    let mail = format!("URI:{CALLER},email:a@cell.test");
    let cases = [
        ("exactly an hour", &one, 3600, Some(200)),
        ("a second over an hour", &one, 3601, None),
        ("two URI names", &two, 1800, None),
        ("a URI and a DNS name", &dns, 1800, None),
        ("no URI name", &none, 1800, None),
        ("a URI and an IP address", &ip, 1800, None),
        ("a URI and a mail address", &mail, 1800, None),
    ];
    for (case, names, life, expected) in cases {
        let from = now_seconds() - 60;
        let folder = pki.issue_names(names, from, from + life);
        let files = Files::new(folder).unwrap();
        let to = (address, SERVER.to_owned());
        let call = ("/wallet.v1.Test/Do", None);
        let time = Duration::from_secs(10);
        let answer = post(&files, to, call, "{}".to_owned(), time).await;
        assert_eq!(answer.map(|a| a.0), expected, "{case}");
    }
}
