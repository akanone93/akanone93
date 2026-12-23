// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Values that stand in a statement as one text, each with exactly one written form.

use alloc::borrow::ToOwned as _;
use alloc::string::{String, ToString as _};

use aws_lc_rs::digest;

use crate::{Refusal, base64url};

/// A value with exactly one written form. A second form of the same value is refused.
pub trait Word: Sized {
    /// Understands a text without looking whether it is the one written form. Use [`Word::read`].
    #[doc(hidden)]
    fn guess(text: &str) -> Option<Self>;

    /// The one written form.
    fn write(&self) -> String;

    /// Reads the one written form and refuses every other text.
    ///
    /// # Errors
    /// [`Refusal::Content`] if the text is not the written form of a value of this type.
    fn read(text: &str) -> Result<Self, Refusal> {
        Self::guess(text)
            .filter(|word| word.write() == text)
            .ok_or(Refusal::Content)
    }
}

/// An enumeration of the contract: a closed list of values.
pub trait Closed: Word + 'static {
    /// Every value, in the order of the declaration.
    const ALL: &'static [Self];
}

/// Declares an enumeration with the text of each value. Another text is refused.
macro_rules! codes {
    ($(#[$doc:meta])* $vis:vis enum $name:ident {
        $($(#[$variant_doc:meta])+ $variant:ident = $text:literal,)+
    }) => {
        $(#[$doc])*
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        $vis enum $name {
            $($(#[$variant_doc])+ $variant,)+
        }

        impl $crate::words::Closed for $name {
            const ALL: &'static [Self] = &[$(Self::$variant,)+];
        }

        impl $crate::words::Word for $name {
            fn guess(text: &str) -> Option<Self> {
                match text {
                    $($text => Some(Self::$variant),)+
                    _ => None,
                }
            }

            fn write(&self) -> alloc::string::String {
                match self {
                    $(Self::$variant => $text.into(),)+
                }
            }
        }
    };
}

/// Declares one type for each prefix of an ID. An ID with another prefix is refused.
macro_rules! ids {
    ($($(#[$doc:meta])+ $name:ident = $prefix:literal,)+) => {$(
        $(#[$doc])+
        #[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
        pub struct $name(String);

        impl Word for $name {
            fn guess(text: &str) -> Option<Self> {
                is_id($prefix, text).then(|| Self(text.to_owned()))
            }

            fn write(&self) -> String {
                self.0.clone()
            }
        }
    )+};
}

ids! {
    /// ID of the outlet of an agent, `agt_…`.
    AgentId = "agt_",
    /// ID of an application, such as a registration, `app_…`.
    ApplicationId = "app_",
    /// ID of an approval, `apr_…`. A recovery is one too.
    ApprovalId = "apr_",
    /// ID of a biller, `bil_…`.
    BillerId = "bil_",
    /// ID of a cell, `cel_…`.
    CellId = "cel_",
    /// ID of a container of payments, `blk_…`.
    ContainerId = "blk_",
    /// ID of a savings group, `grp_…`.
    GroupId = "grp_",
    /// ID of an institution, `ins_…`.
    InstitutionId = "ins_",
    /// ID of an instruction, `itr_…`.
    InstructionId = "itr_",
    /// ID of a ledger account, `lac_…`.
    LedgerAccountId = "lac_",
    /// ID of a loan, `lon_…`.
    LoanId = "lon_",
    /// ID of a mandate, `mnd_…`.
    MandateId = "mnd_",
    /// ID of a merchant, `mer_…`.
    MerchantId = "mer_",
    /// ID of a movement, `mov_…`.
    MovementId = "mov_",
    /// ID of a partner, `ptn_…`.
    PartnerId = "ptn_",
    /// ID of a party, `pty_…`.
    PartyId = "pty_",
    /// ID of a permit, `prm_…`.
    PermitId = "prm_",
    /// ID of a quote, `qte_…`.
    QuoteId = "qte_",
    /// ID of a goal or deposit, `sav_…`.
    SavingsId = "sav_",
    /// ID of a session, `ses_…`.
    SessionId = "ses_",
    /// ID of a staff person, `stf_…`.
    StaffId = "stf_",
    /// ID of a list of staff keys, `skl_…`.
    StaffListId = "skl_",
    /// ID of a stop order, `stp_…`.
    StopId = "stp_",
    /// ID of a till, `til_…`.
    TillId = "til_",
}

/// A prefix and 128 bits as 26 characters of lower-case Crockford Base32.
fn is_id(prefix: &str, text: &str) -> bool {
    text.strip_prefix(prefix).is_some_and(|tail| {
        tail.len() == 26
            && tail.starts_with(|first| ('0'..='7').contains(&first))
            && tail
                .bytes()
                .all(|letter| b"0123456789abcdefghjkmnpqrstvwxyz".contains(&letter))
    })
}

/// A text without a form of its own, never empty. It may hold something of a person, so it cannot
/// be printed.
#[derive(Clone, PartialEq, Eq)]
pub struct Text(String);

impl Text {
    /// The text itself, for comparing with what the receiver knows.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Word for Text {
    fn guess(text: &str) -> Option<Self> {
        (!text.is_empty()).then(|| Self(text.to_owned()))
    }

    fn write(&self) -> String {
        self.0.clone()
    }
}

/// A SHA-256, written in base64url without padding like the thumbprint of a key.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Hash([u8; 32]);

impl Hash {
    /// The SHA-256 of these bytes.
    #[must_use]
    pub fn of(bytes: &[u8]) -> Self {
        let mut hash = [0; 32];
        let digest = digest::digest(&digest::SHA256, bytes);
        for (to, from) in hash.iter_mut().zip(digest.as_ref()) {
            *to = *from;
        }
        Self(hash)
    }

    /// The 32 bytes.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

impl From<[u8; 32]> for Hash {
    fn from(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }
}

impl Word for Hash {
    fn guess(text: &str) -> Option<Self> {
        base64url::decode(text)?.try_into().ok().map(Self)
    }

    fn write(&self) -> String {
        base64url::encode(&self.0)
    }
}

/// A count or running number.
impl Word for u64 {
    fn guess(text: &str) -> Option<Self> {
        text.parse().ok()
    }

    fn write(&self) -> String {
        self.to_string()
    }
}

/// An amount in the smallest unit of its currency: above zero and within a signed 64-bit integer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Amount(u64);

impl Amount {
    /// Refuses zero and what does not fit into a signed 64-bit integer.
    ///
    /// # Errors
    /// [`Refusal::Content`].
    pub fn new(minor_units: u64) -> Result<Self, Refusal> {
        if minor_units == 0 || i64::try_from(minor_units).is_err() {
            return Err(Refusal::Content);
        }
        Ok(Self(minor_units))
    }

    /// The number of smallest units.
    #[must_use]
    pub const fn minor_units(self) -> u64 {
        self.0
    }
}

impl Word for Amount {
    fn guess(text: &str) -> Option<Self> {
        Self::new(text.parse().ok()?).ok()
    }

    fn write(&self) -> String {
        self.0.to_string()
    }
}

/// What an account holds in the smallest unit of its currency: zero or more, and within a signed
/// 64-bit integer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Balance(u64);

impl Balance {
    /// Refuses what does not fit into a signed 64-bit integer.
    ///
    /// # Errors
    /// [`Refusal::Content`].
    pub fn new(minor_units: u64) -> Result<Self, Refusal> {
        if i64::try_from(minor_units).is_err() {
            return Err(Refusal::Content);
        }
        Ok(Self(minor_units))
    }

    /// The number of smallest units.
    #[must_use]
    pub const fn minor_units(self) -> u64 {
        self.0
    }
}

impl Word for Balance {
    fn guess(text: &str) -> Option<Self> {
        Self::new(text.parse().ok()?).ok()
    }

    fn write(&self) -> String {
        self.0.to_string()
    }
}

/// A currency code of three capital letters. Whether the currency exists is not checked here.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Currency(String);

impl Word for Currency {
    fn guess(text: &str) -> Option<Self> {
        let fits = text.len() == 3 && text.bytes().all(|letter| letter.is_ascii_uppercase());
        fits.then(|| Self(text.to_owned()))
    }

    fn write(&self) -> String {
        self.0.clone()
    }
}

/// Whose money it is: a party or the institution itself.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Owner {
    /// A person or organisation.
    Party(PartyId),
    /// The institution.
    Institution(InstitutionId),
}

impl Word for Owner {
    fn guess(text: &str) -> Option<Self> {
        PartyId::guess(text)
            .map(Self::Party)
            .or_else(|| InstitutionId::guess(text).map(Self::Institution))
    }

    fn write(&self) -> String {
        match self {
            Self::Party(id) => id.write(),
            Self::Institution(id) => id.write(),
        }
    }
}
