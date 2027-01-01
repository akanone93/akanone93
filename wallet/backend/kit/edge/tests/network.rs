// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The network address of a call is that of its connection.
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "a test fails loudly"
)]

use std::net::IpAddr;

use aws_lc_rs::hmac;
use kit_contract::Hash;
use kit_edge::network::{NETWORK_HEADER, set_network};

fn key(byte: u8) -> hmac::Key {
    hmac::Key::new(hmac::HMAC_SHA256, &[byte; 32])
}

fn told(key: &hmac::Key, from: &str) -> String {
    let mut headers = vec![
        ("Wallet-Network".to_owned(), "aa".repeat(32)),
        ("wallet-pass".to_owned(), "{}".to_owned()),
        (" wallet-network ".to_owned(), "bb".repeat(32)),
    ];
    set_network(key, from.parse::<IpAddr>().unwrap(), &mut headers);
    assert_eq!(headers.len(), 2, "{headers:?}");
    assert_eq!(headers[0].0, "wallet-pass");
    assert_eq!(headers[1].0, NETWORK_HEADER);
    headers[1].1.clone()
}

// Verifies: IDN-120.
#[test]
fn what_a_caller_sent_is_dropped_and_the_connection_decides() {
    let one = told(&key(1), "192.0.2.7");
    assert!(Hash::parse(&one).is_ok(), "{one}");
    assert_ne!(one, "aa".repeat(32));
    assert_eq!(one, told(&key(1), "::ffff:192.0.2.7"));
    assert_ne!(one, told(&key(1), "192.0.2.8"));
    assert_ne!(one, told(&key(2), "192.0.2.7"));
}
