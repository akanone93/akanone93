// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The idempotency key of a request.

use kit_errors::GeneralError;

use crate::RowId;

/// The value of the header `Idempotency-Key`: a UUID that the caller has made for one intention
/// of a person.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct IdempotencyKey(RowId);

impl IdempotencyKey {
    /// Reads a UUID in its usual form with 36 characters. Refuses every other form, and the
    /// constant UUIDs without a version, which no caller has made for one intention.
    ///
    /// # Errors
    /// `InvalidRequest` with the field `idempotency_key`.
    pub fn parse(text: &str) -> Result<Self, GeneralError> {
        uuid_bytes(text)
            .map(|bytes| Self(RowId::new(bytes)))
            .ok_or(GeneralError::InvalidRequest {
                field: "idempotency_key",
            })
    }

    /// The key of a request that this program makes itself, for example from the ID of a step.
    #[must_use]
    pub const fn of_row(id: RowId) -> Self {
        Self(id)
    }

    /// The key as the bytes of a column.
    #[must_use]
    pub const fn row(self) -> RowId {
        self.0
    }
}

impl std::fmt::Display for IdempotencyKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for (place, byte) in self.0.as_bytes().iter().enumerate() {
            if matches!(place, 4 | 6 | 8 | 10) {
                f.write_str("-")?;
            }
            write!(f, "{byte:02x}")?;
        }
        Ok(())
    }
}

fn uuid_bytes(text: &str) -> Option<[u8; 16]> {
    let groups: Vec<&str> = text.split('-').collect();
    let lengths = groups.iter().map(|group| group.len());
    if !lengths.eq([8, 4, 4, 4, 12]) {
        return None;
    }
    let digits = groups.concat();
    if !digits.bytes().all(|sign| sign.is_ascii_hexdigit()) {
        return None;
    }
    let version = digits.as_bytes().get(12)?;
    let variant = digits.as_bytes().get(16)?;
    if !matches!(version, b'1'..=b'8')
        || !matches!(variant.to_ascii_lowercase(), b'8' | b'9' | b'a' | b'b')
    {
        return None;
    }
    u128::from_str_radix(&digits, 16)
        .ok()
        .map(u128::to_be_bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Verifies: ARC-055, ARC-030.
    #[test]
    fn a_key_is_a_uuid_that_somebody_has_made() {
        let text = "0193f0a2-7c4e-7d11-9b6a-2f6c0e9d4a01";
        assert_eq!(IdempotencyKey::parse(text).unwrap().to_string(), text);
        let upper = IdempotencyKey::parse(&text.to_uppercase()).unwrap();
        assert_eq!(upper, IdempotencyKey::parse(text).unwrap());
        for refused in [
            "",
            "00000000-0000-0000-0000-000000000000",
            "ffffffff-ffff-ffff-ffff-ffffffffffff",
            "0193f0a27c4e7d119b6a2f6c0e9d4a01",
            "0193f0a2-7c4e-7d11-9b6a-2f6c0e9d4a0",
            "0193f0a2-7c4e-7d11-9b6a-2f6c0e9d4a0g",
            "0193f0a2-7c4e-7d11-cb6a-2f6c0e9d4a01",
            "+193f0a2-7c4e-7d11-9b6a-2f6c0e9d4a01",
            "{0193f0a2-7c4e-7d11-9b6a-2f6c0e9d4a01}",
            " 0193f0a2-7c4e-7d11-9b6a-2f6c0e9d4a01",
        ] {
            let field = "idempotency_key";
            let error = GeneralError::InvalidRequest { field };
            assert_eq!(IdempotencyKey::parse(refused), Err(error), "{refused}");
        }
    }
}
