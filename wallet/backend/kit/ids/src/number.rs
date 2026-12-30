// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Numbers of digits with check digits: wallet numbers and the short numbers of tills and
//! outlets.

use std::fmt;

use kit_class::{Purpose, Secret};

use crate::{IdError, Inside, Random};

const WALLET_BODY: usize = 10;
const WALLET_LEN: usize = 12;
const SHORT_MIN: usize = 6;
const SHORT_MAX: usize = 9;

/// A uniformly drawn digit below `limit` (at most 10).
pub(crate) fn digit(random: &dyn Random, limit: u8) -> u8 {
    let fair = u8::MAX
        .checked_div(limit)
        .map_or(0, |times| times.saturating_mul(limit));
    loop {
        let mut byte = [0_u8];
        random.fill(&mut byte);
        let [drawn] = byte;
        if drawn < fair {
            return drawn.checked_rem(limit).unwrap_or(0);
        }
    }
}

fn to_char(digit: u8) -> char {
    char::from(b'0'.saturating_add(digit))
}

/// The two check digits of ISO 7064 MOD 97-10 for a string of digits.
fn mod97_check(body: &str) -> String {
    let rest = body.bytes().chain(*b"00").fold(0_u32, |rest, byte| {
        let next = rest
            .saturating_mul(10)
            .saturating_add(u32::from(byte.saturating_sub(b'0')));
        next % 97
    });
    format!("{:02}", 98_u32.saturating_sub(rest))
}

/// A wallet number of the form `own`: ten digits, the first not 0, and two check digits. Personal
/// data: it has no `Display`, its `Debug` shows nothing, it leaves the type only for a named
/// purpose, and it is overwritten when dropped.
#[derive(PartialEq, Eq)]
pub struct WalletNumber(Secret<String>);

impl WalletNumber {
    /// A new random number. That it was never given before is the caller's to check.
    #[must_use]
    pub fn new(random: &dyn Random) -> Self {
        let mut body = String::with_capacity(WALLET_LEN);
        body.push(to_char(digit(random, 9).saturating_add(1)));
        for _ in 1..WALLET_BODY {
            body.push(to_char(digit(random, 10)));
        }
        let check = mod97_check(&body);
        body.push_str(&check);
        Self(Secret::new(body))
    }

    /// Reads twelve digits, alone or in three groups of four parted by single spaces.
    ///
    /// # Errors
    /// `Malformed` for another form, `Mistyped` for wrong check digits.
    pub fn parse(text: &str) -> Result<Self, IdError> {
        let groups: Vec<&str> = text.split(' ').collect();
        let grouped = groups.len() == 3 && groups.iter().all(|group| group.len() == 4);
        if groups.len() != 1 && !grouped {
            return Err(IdError::Malformed);
        }
        let number = Self(Secret::new(groups.concat()));
        let digits = number.reveal_for(&Inside);
        if digits.len() != WALLET_LEN
            || !digits.bytes().all(|byte| byte.is_ascii_digit())
            || digits.starts_with('0')
        {
            return Err(IdError::Malformed);
        }
        let (body, check) = digits
            .split_at_checked(WALLET_BODY)
            .ok_or(IdError::Malformed)?;
        if mod97_check(body) != check {
            return Err(IdError::Mistyped);
        }
        Ok(number)
    }

    /// Gives the twelve digits for the named purpose. The caller answers for them from here on.
    #[must_use]
    pub fn reveal_for<P: Purpose>(&self, purpose: &P) -> &str {
        self.0.reveal_for(purpose)
    }
}

/// Unlike a credential, a number of a person may stand in several places.
impl Clone for WalletNumber {
    fn clone(&self) -> Self {
        Self(Secret::new(self.reveal_for(&Inside).to_owned()))
    }
}

impl fmt::Debug for WalletNumber {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("WalletNumber(..)")
    }
}

/// Table of the quasigroup of Damm, which finds every wrong digit and every swap of two
/// neighbours.
const DAMM: [[u8; 10]; 10] = [
    [0, 3, 1, 7, 5, 9, 8, 6, 4, 2],
    [7, 0, 9, 2, 1, 5, 4, 8, 6, 3],
    [4, 2, 0, 6, 8, 7, 1, 3, 5, 9],
    [1, 7, 5, 0, 9, 8, 3, 4, 2, 6],
    [6, 1, 2, 3, 0, 4, 5, 9, 7, 8],
    [3, 6, 7, 4, 2, 0, 9, 5, 8, 1],
    [5, 8, 6, 9, 7, 2, 0, 1, 3, 4],
    [8, 9, 4, 5, 3, 6, 2, 0, 1, 7],
    [9, 4, 3, 8, 6, 1, 7, 2, 0, 5],
    [2, 5, 8, 1, 4, 3, 6, 7, 9, 0],
];

/// The Damm remainder of a string of digits; `None` if a character is not a digit.
fn damm(digits: &str) -> Option<u8> {
    digits.bytes().try_fold(0_u8, |state, byte| {
        let next = usize::from(byte.checked_sub(b'0')?);
        DAMM.get(usize::from(state))?.get(next).copied()
    })
}

/// The number of a till or an outlet: 6 to 9 digits, the first not 0, the last a check digit. A 0 in
/// front would not change the check digit, so a 0 too many could name another till.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ShortNumber(String);

impl ShortNumber {
    /// A new random number of `length` digits, check digit included.
    ///
    /// # Errors
    /// `Length` outside 6 to 9.
    pub fn new(random: &dyn Random, length: usize) -> Result<Self, IdError> {
        if !(SHORT_MIN..=SHORT_MAX).contains(&length) {
            return Err(IdError::Length);
        }
        let first = to_char(digit(random, 9).saturating_add(1));
        let others = (2..length).map(|_| to_char(digit(random, 10)));
        let mut digits: String = std::iter::once(first).chain(others).collect();
        let check = damm(&digits).ok_or(IdError::Malformed)?;
        digits.push(to_char(check));
        Ok(Self(digits))
    }

    /// Reads a number. A module with a narrower range checks the length itself.
    ///
    /// # Errors
    /// `Malformed` for another form, `Mistyped` for a wrong check digit.
    pub fn parse(text: &str) -> Result<Self, IdError> {
        if !(SHORT_MIN..=SHORT_MAX).contains(&text.len()) || text.starts_with('0') {
            return Err(IdError::Malformed);
        }
        match damm(text) {
            Some(0) => Ok(Self(text.to_owned())),
            Some(_) => Err(IdError::Mistyped),
            None => Err(IdError::Malformed),
        }
    }

    /// The digits.
    #[must_use]
    pub fn digits(&self) -> &str {
        &self.0
    }
}
