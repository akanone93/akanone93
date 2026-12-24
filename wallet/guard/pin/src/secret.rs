// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The PIN while it is readable. It exists only in this type and in the buffer from which it was
//! read, and both are overwritten when they are dropped.

use subtle::ConstantTimeEq as _;
use zeroize::Zeroizing;

/// The most digits of a PIN.
const MOST: usize = 8;
/// The fewest digits of a PIN.
const FEWEST: usize = 4;

/// Four to eight digits. It has no way to be printed, copied or written to a message:
///
/// ```compile_fail,E0277
/// fn log(pin: &wallet_pin::Pin) -> String {
///     format!("{pin:?}")
/// }
/// ```
///
/// ```compile_fail,E0599
/// fn twice(pin: &wallet_pin::Pin) -> wallet_pin::Pin {
///     pin.clone()
/// }
/// ```
///
/// Two of them are compared only in constant time, inside this crate:
///
/// ```compile_fail,E0369
/// fn same(one: &wallet_pin::Pin, other: &wallet_pin::Pin) -> bool {
///     one == other
/// }
/// ```
pub struct Pin {
    digits: Zeroizing<[u8; MOST]>,
    length: u8,
}

impl Pin {
    /// Takes the digits as they were typed. Everything else is refused.
    pub(crate) fn read(text: &[u8]) -> Option<Self> {
        let fits = (FEWEST..=MOST).contains(&text.len()) && text.iter().all(u8::is_ascii_digit);
        let length = u8::try_from(text.len()).ok().filter(|_| fits)?;
        let mut digits = Zeroizing::new([0; MOST]);
        for (to, from) in digits.iter_mut().zip(text) {
            *to = *from;
        }
        Some(Self { digits, length })
    }

    /// The digits as they were typed.
    pub(crate) fn digits(&self) -> &[u8] {
        self.digits
            .get(..usize::from(self.length))
            .unwrap_or_default()
    }

    /// Whether both are the same, in a time that does not depend on the digits.
    pub(crate) fn is(&self, other: &Self) -> bool {
        let digits = self.digits.as_slice().ct_eq(other.digits.as_slice());
        (digits & self.length.ct_eq(&other.length)).into()
    }
}

#[cfg(test)]
mod tests {
    use super::Pin;

    // Verifies: IDN-002.
    #[test]
    fn it_takes_four_to_eight_digits_and_nothing_else() {
        for right in ["0000", "738291", "12345678"] {
            assert_eq!(
                Pin::read(right.as_bytes()).unwrap().digits(),
                right.as_bytes()
            );
        }
        for wrong in ["", "123", "123456789", "12a4", "12 4", "١٢٣٤"] {
            assert!(Pin::read(wrong.as_bytes()).is_none());
        }
    }

    // Verifies: IDN-115.
    #[test]
    fn two_are_the_same_only_with_the_same_digits_and_length() {
        let pin = |text: &str| Pin::read(text.as_bytes()).unwrap();
        assert!(pin("738291").is(&pin("738291")));
        assert!(!pin("738291").is(&pin("738219")));
        assert!(!pin("0000").is(&pin("00000")));
    }

    proptest::proptest! {
        // Verifies: IDN-115.
        #[test]
        fn two_entries_are_the_same_only_digit_for_digit(one in "[0-9]{4,8}", other in "[0-9]{4,8}") {
            let read = |text: &str| Pin::read(text.as_bytes()).unwrap();
            proptest::prop_assert!(read(&one).is(&read(&one)));
            proptest::prop_assert_eq!(read(&one).is(&read(&other)), one == other);
        }
    }
}
