// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a person confirms: codes and values in one canonical object, in no language.
//!
//! [`content`] is the only maker. A part that checks a confirmation computes the content again
//! from the facts it is about to act on and compares the bytes.

pub(crate) mod acts;
pub(crate) mod declared;
pub(crate) mod facts;
pub(crate) mod movement;
pub(crate) mod payment;
pub(crate) mod reference;
pub(crate) mod row;

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;

use crate::canonical::Sheet;
use crate::members::{INSIDE, Members as _};
use crate::words::{Hash, PartyId};
use crate::{Channel, Instant, Object, Refusal};
use acts::{Act, ActCode};
use reference::Reference;
use row::{Row, RowKey, RowValue};

/// The longest accepted content, in bytes.
const MAX_BYTES: usize = 8 * 1024;
/// The most rows of a content.
const MAX_ROWS: usize = 10;

codes! {
    /// The version of the form.
    enum Version {
        /// The only one.
        One = "1",
    }
}

members! {
    /// The members beside the rows.
    struct Rest {
        "v" version: Version,
        "act" act: ActCode,
        "for" party: Option<PartyId>,
        "ref" reference: Reference,
        "hash" hash: Option<Hash>,
        "until" until: Instant,
    }
}

/// What a confirmation belongs to and how long it counts.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Binding {
    /// The quote, session or other entity. It is used once.
    pub reference: Reference,
    /// From when on the confirmation is void.
    pub until: Instant,
}

/// The content of a confirmation. It exists only as [`content`] has made it or as
/// [`Content::read`] has accepted it, so it always has the rows of its act. It cannot be printed.
#[derive(Clone, PartialEq, Eq)]
pub struct Content {
    act: ActCode,
    rows: Vec<Row>,
    binding: Binding,
    hash: Option<Hash>,
    party: Option<PartyId>,
}

/// Makes the content of a confirmation from the facts of its act, for one channel. The same facts
/// always give the same bytes.
///
/// On USSD the name of a person is masked, the name of a place is cut after 20 characters, and a
/// confirmed name check and charges of zero are left out.
///
/// # Errors
/// [`Refusal::Channel`] if the act cannot be confirmed on this channel, [`Refusal::Content`] if
/// the facts do not fit each other or the act.
pub fn content<A: Act>(facts: &A, binding: &Binding, channel: Channel) -> Result<Content, Refusal> {
    let act = facts.code()?;
    if !act.is_on(channel) {
        return Err(Refusal::Channel);
    }
    let content = Content {
        act,
        rows: facts.rows(channel)?,
        binding: binding.clone(),
        hash: facts.hash(),
        party: facts.for_party().cloned(),
    };
    content.checked()
}

impl Content {
    /// Reads a content and refuses every other form: another order or spelling, an act, row, type
    /// or code outside of the closed lists, a value that is not in the form of its type, a row
    /// that is missing, unknown or at another place.
    ///
    /// A content that was read says what somebody has signed. Whether it is right is only known
    /// after [`Content::compare`] with one made from the facts.
    ///
    /// # Errors
    /// [`Refusal::Size`], [`Refusal::Form`] or [`Refusal::Content`].
    pub fn read(bytes: &[u8]) -> Result<Self, Refusal> {
        let Sheet { mut rest, rows } = Sheet::read(bytes, MAX_BYTES)?;
        let Rest {
            version: Version::One,
            act,
            party,
            reference,
            hash,
            until,
        } = Rest::take(&mut rest, INSIDE)?;
        rest.finish()?;
        let content = Self {
            act,
            rows: rows.into_iter().map(Row::take).collect::<Result<_, _>>()?,
            binding: Binding { reference, until },
            hash,
            party,
        };
        content.checked()
    }

    /// The rule for maker and reader.
    fn checked(self) -> Result<Self, Refusal> {
        let fits = self.rows.len() <= MAX_ROWS
            && self
                .act
                .takes(&self.rows, self.binding.reference.kind(), self.hash)
            && self.act.may_be_for(self.party.is_some());
        if fits {
            Ok(self)
        } else {
            Err(Refusal::Content)
        }
    }

    /// The canonical bytes, which are signed.
    ///
    /// # Errors
    /// [`Refusal::Size`] if they are longer than a reader accepts.
    pub fn write(&self) -> Result<String, Refusal> {
        let mut rest = Object::new();
        Rest {
            version: Version::One,
            act: self.act,
            party: self.party.clone(),
            reference: self.binding.reference.clone(),
            hash: self.hash,
            until: self.binding.until,
        }
        .put(&mut rest, INSIDE)?;
        let rows = self.rows.iter().map(Row::put).collect::<Result<_, _>>()?;
        let text = Sheet { rest, rows }.write();
        if text.len() > MAX_BYTES {
            return Err(Refusal::Size);
        }
        Ok(text)
    }

    /// Compares a content that a person has confirmed with this one, which the checking part has
    /// made from the facts it is about to act on.
    ///
    /// # Errors
    /// [`Refusal::Differs`] if one byte differs, or the refusal of [`Content::read`] if the bytes
    /// are no content at all.
    pub fn compare(&self, confirmed: &[u8]) -> Result<(), Refusal> {
        if self.write()?.as_bytes() == confirmed {
            return Ok(());
        }
        Self::read(confirmed).and(Err(Refusal::Differs))
    }

    /// The act.
    #[must_use]
    pub const fn act(&self) -> ActCode {
        self.act
    }

    /// The rows in their order.
    #[must_use]
    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    /// The value of a row, if it is there.
    #[must_use]
    pub fn row(&self, key: RowKey) -> Option<&RowValue> {
        acts::find(&self.rows, key)
    }

    /// The person for whom somebody else confirms, the member `for`.
    #[must_use]
    pub const fn for_party(&self) -> Option<&PartyId> {
        self.party.as_ref()
    }

    /// What it belongs to and how long it counts.
    #[must_use]
    pub const fn binding(&self) -> &Binding {
        &self.binding
    }

    /// The document, tree of items or envelope that it names.
    #[must_use]
    pub const fn hash(&self) -> Option<Hash> {
        self.hash
    }
}

/// Prints no value, because the rows hold something of a person.
impl fmt::Debug for Content {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str("Content(..)")
    }
}
