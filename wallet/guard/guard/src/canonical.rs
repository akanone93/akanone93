// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the guard hashes itself: complete contents that staff have signed, and hash trees.

use proofs::{Hash, Object, Refusal, Value, Word as _};

use crate::request::Item;

/// One object in the canonical form of the contract. Two members with one name are refused.
#[derive(Default)]
pub(crate) struct Sheet(Vec<(&'static str, Value)>);

impl Sheet {
    pub(crate) fn text(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.0.push((name, Value::Text(value.into())));
        self
    }

    /// Leaves the member out if there is no value.
    pub(crate) fn maybe(self, name: &'static str, value: Option<String>) -> Self {
        match value {
            Some(value) => self.text(name, value),
            None => self,
        }
    }

    /// Leaves the member out if the list is empty.
    pub(crate) fn list(mut self, name: &'static str, values: Vec<String>) -> Self {
        if !values.is_empty() {
            self.0.push((name, Value::List(values)));
        }
        self
    }

    /// The canonical bytes.
    pub(crate) fn write(self) -> Result<String, Refusal> {
        let mut object = Object::new();
        for (name, value) in self.0 {
            object.put(name, value)?;
        }
        Ok(object.write())
    }
}

const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// Base64url without padding.
pub(crate) fn base64url(bytes: &[u8]) -> String {
    let mut text = String::new();
    let (mut held, mut bits) = (0_u32, 0_u32);
    let mut push = |six: u32| {
        let letter = usize::try_from(six & 63)
            .ok()
            .and_then(|six| LETTERS.get(six));
        text.extend(letter.copied().map(char::from));
    };
    for byte in bytes {
        held = (held << 8 | u32::from(*byte)) & 0xffff;
        bits = bits.saturating_add(8);
        while bits >= 6 {
            bits = bits.saturating_sub(6);
            push(held >> bits);
        }
    }
    if bits > 0 {
        push(held << 6_u32.saturating_sub(bits));
    }
    text
}

/// The hash of one item of a tree (RFC 6962): its canonical object with the mark of a leaf.
pub(crate) fn leaf(item: &Item) -> Result<Hash, Refusal> {
    let object = Sheet::default()
        .text("n", item.n.to_string())
        .text("amount", item.amount.write())
        .text("currency", item.currency.write())
        .text("to", item.to.as_str())
        .text("name", item.name.as_str())
        .text("salt", base64url(&item.salt))
        .write()?;
    Ok(Hash::of(&[&[0], object.as_bytes()].concat()))
}

/// The root of the tree that holds this leaf at this place, with 0 for the first.
///
/// The path has no word about the size of the tree. It needs none: up to some height the leaf lies
/// inside whole parts, above it at the right edge, where only the parts on its left have a hash.
/// Place and length of the path give this height.
pub(crate) fn root(leaf: Hash, place: u32, path: &[Hash]) -> Option<Hash> {
    let inside = (0..=32_u32).find(|height| {
        let left = place.checked_shr(*height).unwrap_or(0).count_ones();
        usize::try_from(height.saturating_add(left)) == Ok(path.len())
    })?;
    let mut path = path.iter();
    let mut hash = leaf;
    for height in 0..32_u32 {
        let on_the_right = place >> height & 1 == 1;
        if height >= inside && !on_the_right {
            continue;
        }
        let Some(other) = path.next() else { break };
        let (first, second) = if on_the_right {
            (other, &hash)
        } else {
            (&hash, other)
        };
        hash = Hash::of(&[&[1], first.as_bytes().as_slice(), second.as_bytes()].concat());
    }
    path.next().is_none().then_some(hash)
}

#[cfg(test)]
#[allow(clippy::arithmetic_side_effects, clippy::indexing_slicing)]
mod tests {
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
}
