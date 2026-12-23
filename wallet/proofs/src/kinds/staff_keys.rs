// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `wallet-staff-keys`: the first staff keys of a new cell or of a rebuild.

use alloc::borrow::ToOwned as _;
use alloc::collections::BTreeSet;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use super::{Common, DAY, Kind, Paired};
use crate::statement::{Checked, Statement};
use crate::value::calendar::Date;
use crate::words::{Hash, StaffId, StaffListId, Word};
use crate::{Refusal, base64url, curve};

/// The longest name of a security key (WebAuthn, `credentialIdLength`), in bytes.
const MAX_CREDENTIAL: usize = 1023;

/// One security key of a staff person, written as `<staff ID>;<credential ID>;<public key>;<first
/// day>;<last day>`. It names no right.
#[derive(Clone, PartialEq, Eq)]
pub struct StaffKey {
    staff: StaffId,
    credential: Vec<u8>,
    public: Vec<u8>,
    first_day: Date,
    last_day: Date,
}

impl StaffKey {
    /// `public` is the uncompressed point of 65 bytes. Refuses a point that is not on the curve
    /// P-256, a credential ID that is empty or longer than 1023 bytes, and a last day before the
    /// first.
    ///
    /// # Errors
    /// [`Refusal::Key`] for the point, [`Refusal::Content`] for the rest.
    pub fn new(
        staff: StaffId,
        credential: &[u8],
        public: &[u8],
        (first_day, last_day): (Date, Date),
    ) -> Result<Self, Refusal> {
        if !curve::is_p256_point(public) {
            return Err(Refusal::Key);
        }
        if !(1..=MAX_CREDENTIAL).contains(&credential.len()) || last_day < first_day {
            return Err(Refusal::Content);
        }
        Ok(Self {
            staff,
            credential: credential.to_owned(),
            public: public.to_owned(),
            first_day,
            last_day,
        })
    }

    /// The staff person.
    #[must_use]
    pub const fn staff(&self) -> &StaffId {
        &self.staff
    }

    /// The credential ID of the security key.
    #[must_use]
    pub fn credential(&self) -> &[u8] {
        &self.credential
    }

    /// The public key, an uncompressed point of P-256.
    #[must_use]
    pub fn public(&self) -> &[u8] {
        &self.public
    }

    /// The first day on which the key counts.
    #[must_use]
    pub const fn first_day(&self) -> Date {
        self.first_day
    }

    /// The last day on which the key counts.
    #[must_use]
    pub const fn last_day(&self) -> Date {
        self.last_day
    }
}

impl Word for StaffKey {
    fn guess(text: &str) -> Option<Self> {
        let mut parts = text.split(';');
        let staff = StaffId::guess(parts.next()?)?;
        let credential = base64url::decode(parts.next()?)?;
        let public = base64url::decode(parts.next()?)?;
        let days = (Date::guess(parts.next()?)?, Date::guess(parts.next()?)?);
        let key = Self::new(staff, &credential, &public, days).ok()?;
        parts.next().is_none().then_some(key)
    }

    fn write(&self) -> String {
        let (staff, first, last) = (
            self.staff.write(),
            self.first_day.write(),
            self.last_day.write(),
        );
        let [credential, public] =
            [&self.credential, &self.public].map(|part| base64url::encode(part));
        format!("{staff};{credential};{public};{first};{last}")
    }
}

members! {
    /// `wallet-staff-keys`: the list of a key ceremony. It counts only with the signatures of two
    /// custodians over the same payload.
    pub struct StaffKeys {
        /// Number of the list, beginning with 1 and rising without gaps.
        "n" n: u64,
        /// Hash of the payload of the list before; none in the first.
        "before" before: Option<Hash>,
        /// The keys.
        "keys" keys: Vec<StaffKey>,
    }
}

impl Kind for StaffKeys {
    const TYP: &'static str = "wallet-staff-keys";
    const MAX_BYTES: usize = 1024 * 1024;
    /// The time after which the keys of the custodians are exchanged.
    const LONGEST: u64 = 5 * 366 * DAY;

    /// One key for two entries would let one person sign as two.
    fn fits(&self, common: &Common) -> bool {
        let (mut credentials, mut publics) = (BTreeSet::new(), BTreeSet::new());
        common.is_named_by::<StaffListId>()
            && self.n > 0
            && self.before.is_some() == (self.n > 1)
            && self
                .keys
                .iter()
                .all(|key| credentials.insert(&key.credential) && publics.insert(&key.public))
    }
}

impl Paired for StaffKeys {}

impl Statement<Checked<StaffKeys>> {
    /// Refuses a list that is not the next one. `last` is number and
    /// [`payload_hash`](Statement::payload_hash) of the list that the receiver has taken last,
    /// from its own store; nothing where it has none.
    ///
    /// # Errors
    /// [`Refusal::Differs`].
    pub fn follows(&self, last: Option<(u64, Hash)>) -> Result<(), Refusal> {
        let (number, before) = last.map_or((0, None), |(last, hash)| (last, Some(hash)));
        let new = self.body();
        if number.checked_add(1) == Some(new.n) && new.before == before {
            Ok(())
        } else {
            Err(Refusal::Differs)
        }
    }
}
