// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Values of the class secret.

use subtle::ConstantTimeEq;
use zeroize::{Zeroize, ZeroizeOnDrop};

use crate::Purpose;

/// A key, token, recovery value, one-time code or credential. It is overwritten when dropped,
/// cannot be copied, and refuses to become text for a log, event, record or error.
///
/// Moving a value can leave its old bytes behind, so a long secret belongs into a `Vec`, a `Box` or
/// a `String` that has its full size from the start.
///
/// ```compile_fail
/// // Verifies: ARC-091, SCR-161.
/// let key = kit_class::Secret::new([7_u8; 32]);
/// let copy = key.clone();
/// ```
///
/// ```compile_fail
/// // Verifies: SCR-045.
/// let key = kit_class::Secret::new([7_u8; 32]);
/// let shown = format!("{key:?}");
/// ```
pub struct Secret<T: Zeroize> {
    value: T,
}

impl<T: Zeroize> Secret<T> {
    /// Protects a value.
    #[must_use]
    pub const fn new(value: T) -> Self {
        Self { value }
    }

    /// Gives the bare value for the named purpose. The caller must not keep a copy of it.
    #[must_use]
    pub fn reveal_for<P: Purpose>(&self, _purpose: &P) -> &T {
        &self.value
    }
}

/// Compares in constant time. Only a difference in length can be measured from outside.
impl<T: Zeroize + AsRef<[u8]>> PartialEq for Secret<T> {
    fn eq(&self, other: &Self) -> bool {
        self.value.as_ref().ct_eq(other.value.as_ref()).into()
    }
}

impl<T: Zeroize + AsRef<[u8]>> Eq for Secret<T> {}

impl<T: Zeroize> Drop for Secret<T> {
    fn drop(&mut self) {
        self.value.zeroize();
    }
}

impl<T: Zeroize> ZeroizeOnDrop for Secret<T> {}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use super::*;

    struct Watched(Rc<Cell<u32>>);

    impl Zeroize for Watched {
        fn zeroize(&mut self) {
            self.0.set(self.0.get().saturating_add(1));
        }
    }

    // Verifies: ARC-091.
    #[test]
    fn a_secret_is_overwritten_once_when_dropped() {
        let overwritten = Rc::new(Cell::new(0));
        let secret = Secret::new(Watched(Rc::clone(&overwritten)));
        assert_eq!(overwritten.get(), 0);
        drop(secret);
        assert_eq!(overwritten.get(), 1);
    }

    // Verifies: ARC-091.
    #[test]
    fn secrets_are_compared_by_all_their_bytes() {
        let secret = |bytes: &[u8]| Secret::new(bytes.to_vec());
        assert!(secret(b"") == secret(b""));
        assert!(secret(b"abc") == secret(b"abc"));
        for other in [&b""[..], b"ab", b"abcd", b"Abc", b"abC"] {
            assert!(secret(b"abc") != secret(other));
        }
        assert!(Secret::new([7_u8; 32]) == Secret::new([7_u8; 32]));
        assert!(Secret::new(String::from("a")) != Secret::new(String::from("b")));
    }
}
