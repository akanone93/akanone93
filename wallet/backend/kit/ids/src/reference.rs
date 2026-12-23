// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The movement reference that people read, say and type.
//!
//! The check character makes the weighted sum of all eleven characters zero in the field of
//! 32 elements, with a different weight for every place. So one wrong character and any swap
//! of two characters are found.

use std::fmt;

use crate::{IdError, Random, base32};

const DATA: usize = 10;
const ALL: usize = 11;

/// Multiplies by the generator of the field (polynomial x^5 + x^2 + 1).
fn double(value: u8) -> u8 {
    let shifted = value << 1;
    if shifted & 32 == 0 {
        shifted
    } else {
        shifted ^ 0b10_0101
    }
}

/// The sum with weight 1 for the last value, doubling towards the first.
fn weighted(values: impl Iterator<Item = u8>) -> u8 {
    values.fold(0, |sum, value| double(sum) ^ value)
}

/// Ten characters of Crockford Base32 and a check character. Refuses every other text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MovementReference([u8; ALL]);

impl MovementReference {
    /// A new random reference. Uniqueness within an institution is the caller's to check.
    #[must_use]
    pub fn new(random: &dyn Random) -> Self {
        let mut data = [0_u8; DATA];
        random.fill(&mut data);
        let mut values = [0_u8; ALL];
        for (target, byte) in values.iter_mut().zip(data) {
            *target = byte & 31;
        }
        // The check place is still zero, so this sum is exactly what it must cancel.
        let check = weighted(values.iter().copied());
        if let Some(last) = values.last_mut() {
            *last = check;
        }
        Self(values)
    }

    /// Reads a reference, as eleven characters or grouped as `XXXX-XXXX-XXX`, in either case.
    ///
    /// # Errors
    /// `Mistyped` for every text that is not a reference with a fitting check character.
    pub fn parse(text: &str) -> Result<Self, IdError> {
        let mut parts = text.split('-');
        let compact = match (parts.next(), parts.next(), parts.next(), parts.next()) {
            (Some(all), None, ..) => all.to_owned(),
            (Some(a), Some(b), Some(c), None) if a.len() == 4 && b.len() == 4 => [a, b, c].concat(),
            _ => return Err(IdError::Mistyped),
        };
        if compact.len() != ALL {
            return Err(IdError::Mistyped);
        }
        let mut values = [0_u8; ALL];
        for (target, byte) in values.iter_mut().zip(compact.bytes()) {
            *target = base32::value(byte.to_ascii_uppercase()).ok_or(IdError::Mistyped)?;
        }
        if weighted(values.iter().copied()) != 0 {
            return Err(IdError::Mistyped);
        }
        Ok(Self(values))
    }
}

impl fmt::Display for MovementReference {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (place, value) in self.0.iter().enumerate() {
            if place == 4 || place == 8 {
                f.write_str("-")?;
            }
            write!(f, "{}", base32::symbol(*value))?;
        }
        Ok(())
    }
}
