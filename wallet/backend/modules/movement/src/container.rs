// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The hash tree of a container (MOV-080, proofs §5): the leaf of an item, the root that the one
//! confirmation names, and the path of each item (RFC 6962 hashing).

use proofs::{Hash, Object, Refusal, Value};

/// What one item of a container says.
pub struct ContainerLeaf<'a> {
    /// Number of the item, from 1.
    pub n: u32,
    /// Amount in the smallest units.
    pub amount: u64,
    /// Currency of the amount.
    pub currency: &'a str,
    /// Destination in its machine form.
    pub to: &'a str,
    /// Name of the receiver as confirmed.
    pub name: &'a str,
    /// The random part, as written in the request.
    pub salt: &'a str,
}

impl ContainerLeaf<'_> {
    /// The canonical object of the leaf.
    ///
    /// # Errors
    /// [`Refusal::Content`] for an empty member.
    pub fn bytes(&self) -> Result<Vec<u8>, Refusal> {
        let mut object = Object::new();
        for (name, value) in [
            ("n", self.n.to_string()),
            ("amount", self.amount.to_string()),
            ("currency", self.currency.to_owned()),
            ("to", self.to.to_owned()),
            ("name", self.name.to_owned()),
            ("salt", self.salt.to_owned()),
        ] {
            object.put(name, Value::Text(value))?;
        }
        Ok(object.write().into_bytes())
    }
}

/// The root over these leaves and the path of each, its hashes one after the other from the
/// leaf upwards. Nothing without a leaf.
#[must_use]
pub fn container_tree(leaves: &[Vec<u8>]) -> Option<(Hash, Vec<Vec<u8>>)> {
    let mut paths = vec![Vec::new(); leaves.len()];
    let root = branch(leaves, &mut paths)?;
    Some((root, paths))
}

fn branch(leaves: &[Vec<u8>], paths: &mut [Vec<u8>]) -> Option<Hash> {
    if let [leaf] = leaves {
        return Some(Hash::of(&[&[0_u8], leaf.as_slice()].concat()));
    }
    // The largest power of two below the number of leaves.
    let split = leaves.len().checked_next_power_of_two()? >> 1;
    let (left, right) = leaves.split_at_checked(split)?;
    let (left_paths, right_paths) = paths.split_at_mut_checked(split)?;
    let first = branch(left, left_paths)?;
    let second = branch(right, right_paths)?;
    for path in left_paths {
        path.extend_from_slice(second.as_bytes());
    }
    for path in right_paths {
        path.extend_from_slice(first.as_bytes());
    }
    let node = [&[1_u8][..], first.as_bytes(), second.as_bytes()].concat();
    Some(Hash::of(&node))
}
