// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A list of names as one value of an error (W-0027 no. 14), such as the fields that are missing
//! in a request or the other ways to reach a receiver.

/// Every name that a list can hold, in the order in which it is written. A name that a person or
/// another system made up has no place here, so a list can never carry free text.
const REGISTER: [&str; 26] = [
    "bank_account",
    "claim_transfer",
    "code",
    "fields",
    "payee.account",
    "payee.address",
    "payee.birth_date",
    "payee.country",
    "payee.identity_number",
    "payee.name",
    "payee.nationality",
    "payee.phone",
    "payee.town",
    "payer.account",
    "payer.address",
    "payer.birth_date",
    "payer.country",
    "payer.identity_number",
    "payer.name",
    "payer.nationality",
    "payer.phone",
    "payer.town",
    "purpose_code",
    "relation_code",
    "source_of_funds_code",
    "wallet_number",
];

/// At most 20 names of the register, each once.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Names(u64);

impl Names {
    /// The most names of one list.
    pub const MOST: u32 = 20;

    /// The list without a name.
    pub const NONE: Self = Self(0);

    /// The list with this name as well, or nothing where the register does not have the name or
    /// the list is full.
    #[must_use]
    pub fn with(self, name: &str) -> Option<Self> {
        let place = REGISTER.binary_search(&name).ok()?;
        let one = 1_u64.checked_shl(u32::try_from(place).ok()?)?;
        let more = Self(self.0 | one);
        (more.len() <= Self::MOST).then_some(more)
    }

    /// The list of these names, or nothing where one of them does not fit or stands there twice.
    #[must_use]
    pub fn of<'a>(names: impl IntoIterator<Item = &'a str>) -> Option<Self> {
        names.into_iter().try_fold(Self::NONE, |list, name| {
            let more = list.with(name)?;
            (more != list).then_some(more)
        })
    }

    /// How many names the list has.
    #[must_use]
    pub const fn len(self) -> u32 {
        self.0.count_ones()
    }

    /// Whether the list has no name.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// The names in the order of the register, whatever order they were given in.
    pub fn iter(self) -> impl Iterator<Item = &'static str> {
        (0_u32..)
            .zip(REGISTER)
            .filter(move |(place, _)| self.0.checked_shr(*place).is_some_and(|bits| bits & 1 == 1))
            .map(|(_, name)| name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Verifies: ARC-058, ARC-063.
    #[test]
    fn a_list_holds_only_names_of_the_register() {
        assert!(REGISTER.is_sorted_by(|a, b| a < b));
        assert!(REGISTER.len() <= 64);
        for name in REGISTER {
            let formed = |b: u8| b.is_ascii_lowercase() || b == b'_' || b == b'.';
            assert!(name.bytes().all(formed) && name.len() <= 50, "{name}");
            assert_eq!(
                Names::of([name]).map(|n| n.iter().collect()),
                Some(vec![name])
            );
        }
        for name in ["", "Payee.name", "payee.name ", "+999911000001", "a person"] {
            assert_eq!(Names::NONE.with(name), None, "{name}");
        }
        assert_eq!(Names::of(["fields", "fields"]), None);
        let list = Names::of(["payer.town", "code"]).unwrap();
        assert_eq!(list.iter().collect::<Vec<_>>(), ["code", "payer.town"]);
        assert_eq!((list.len(), list.is_empty()), (2, false));
        let twenty = Names::of(REGISTER.into_iter().take(20)).unwrap();
        assert_eq!(twenty.with("source_of_funds_code"), None);
        assert_eq!(twenty.with("code"), Some(twenty));
    }
}
