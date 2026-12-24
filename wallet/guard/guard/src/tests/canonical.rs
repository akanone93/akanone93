// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Tests of `canonical.rs`.

#![allow(clippy::arithmetic_side_effects, clippy::indexing_slicing)]
use proofs::{Hash, Word as _};

use super::{base64url, root};

/// The tree of RFC 6962 §2.1, written from its definition.
fn tree(leaves: &[Hash]) -> Hash {
    if let [one] = leaves {
        return *one;
    }
    let split = leaves.len().next_power_of_two() / 2;
    let (left, right) = leaves.split_at(split);
    node(tree(left), tree(right))
}

fn node(left: Hash, right: Hash) -> Hash {
    Hash::of(&[&[1], left.as_bytes().as_slice(), right.as_bytes()].concat())
}

/// The path of RFC 6962 §2.1.1.
fn path(place: usize, leaves: &[Hash]) -> Vec<Hash> {
    if leaves.len() == 1 {
        return Vec::new();
    }
    let split = leaves.len().next_power_of_two() / 2;
    let (left, right) = leaves.split_at(split);
    if place < split {
        [path(place, left), vec![tree(right)]].concat()
    } else {
        [path(place - split, right), vec![tree(left)]].concat()
    }
}

// Verifies: GRD-005.
#[test]
fn a_path_leads_to_the_root_for_every_place_and_size() {
    for size in 1..=40_usize {
        let leaves: Vec<Hash> = (0..size).map(|n| Hash::of(&n.to_be_bytes())).collect();
        let top = tree(&leaves);
        for place in 0..size {
            let path = path(place, &leaves);
            let n = u32::try_from(place).unwrap();
            assert_eq!(
                root(leaves[place], n, &path),
                Some(top),
                "{place} of {size}"
            );
            for (other, leaf) in leaves.iter().enumerate() {
                if other != place {
                    assert_ne!(root(*leaf, n, &path), Some(top));
                }
            }
        }
    }
}

#[test]
fn base64url_is_that_of_the_library() {
    let hash = Hash::of(b"sample");
    assert_eq!(base64url(hash.as_bytes()), hash.write());
    assert_eq!(base64url(&[0xfb]), "-w");
    assert_eq!(base64url(&[0xfb, 0xff]), "-_8");
    assert_eq!(base64url(&[]), "");
}
