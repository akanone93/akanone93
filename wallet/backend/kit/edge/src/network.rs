// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The header `wallet-network` of a call that the edge hands on: the keyed hash of the
//! address of the connection, never what a caller sent.

use std::net::IpAddr;

use aws_lc_rs::hmac;

/// The name of the header.
pub const NETWORK_HEADER: &str = "wallet-network";

/// Drops every `wallet-network` that arrived, in any case of letters, and adds the one of this
/// connection. `from` is the address of the connection itself, never one that a header names.
pub fn set_network(key: &hmac::Key, from: IpAddr, headers: &mut Vec<(String, String)>) {
    headers.retain(|(name, _)| !name.trim().eq_ignore_ascii_case(NETWORK_HEADER));
    // One address has one hash, however the listener wrote it.
    let address = from.to_canonical().to_string();
    let tag = hmac::sign(key, address.as_bytes());
    let nibbles = tag.as_ref().iter().flat_map(|byte| [byte >> 4, byte & 15]);
    let hash = nibbles
        .filter_map(|nibble| char::from_digit(u32::from(nibble), 16))
        .collect();
    headers.push((NETWORK_HEADER.to_owned(), hash));
}
