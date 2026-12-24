// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Small helpers of the operations on rights and changes.

use core::fmt::Write as _;

use kit_contract::{Code, Hash, PersonalText, Token, UuidText};
use kit_db::RowId;
use kit_errors::GeneralError;
use kit_ids::StaffId;

use crate::fault::Fault;
use crate::module::{id, uuid_row};
use crate::persons::Shown;
use crate::{Outside, StaffError};

pub(crate) fn hex(bytes: &[u8]) -> String {
    let mut out = String::new();
    for byte in bytes {
        // Writing into a text cannot fail.
        let _ = write!(out, "{byte:02x}");
    }
    out
}

fn dashed(hex: &str) -> String {
    let mut out = String::new();
    for (place, digit) in hex.chars().take(32).enumerate() {
        if [8, 12, 16, 20].contains(&place) {
            out.push('-');
        }
        out.push(digit);
    }
    out
}

/// The reference of a change of this module: the start of the digest of its content, in the
/// form of a UUID, so that the same content asks for the same change.
pub(crate) fn reference_of(content: &str) -> String {
    dashed(&hex(proofs::Hash::of(content.as_bytes()).as_bytes()))
}

pub(crate) fn uuid_of(row: RowId) -> String {
    dashed(&hex(row.as_bytes()))
}

/// The subject of events about something that has a name and no ID.
pub(crate) fn named_subject(kind: &str, name: &str) -> String {
    let hash = proofs::Hash::of(name.as_bytes());
    let first = hash.as_bytes().iter().take(7);
    let number = first.fold(0_u64, |number, &byte| (number << 8) | u64::from(byte));
    format!("{kind}:{number}")
}

pub(crate) fn uuid_text(row: RowId) -> Result<UuidText, Fault> {
    UuidText::parse(&uuid_of(row)).map_err(|_| Fault::Damaged)
}

pub(crate) fn row_of(text: &UuidText, field: &'static str) -> Result<RowId, Fault> {
    uuid_row(text.as_str()).ok_or(Fault::invalid(field))
}

pub(crate) fn digest_of(content: &[u8]) -> Result<Hash, Fault> {
    let text = hex(proofs::Hash::of(content).as_bytes());
    Hash::parse(&text).map_err(|_| Fault::Damaged)
}

pub(crate) fn number(etag: i64) -> Result<Token, Fault> {
    Token::parse(&etag.to_string()).map_err(|_| Fault::Damaged)
}

pub(crate) fn staff_id(row: RowId) -> Result<StaffId, Fault> {
    id(row, StaffId::from_bytes)
}

pub(crate) fn staff_ids(rows: &[RowId]) -> Result<Vec<StaffId>, Fault> {
    rows.iter().copied().map(staff_id).collect()
}

/// The words of codes, sorted and each once.
pub(crate) fn words(codes: &[Code]) -> Vec<&str> {
    let mut words: Vec<&str> = codes.iter().map(Code::as_str).collect();
    words.sort_unstable();
    words.dedup();
    words
}

pub(crate) fn codes(words: &[String]) -> Result<Vec<Code>, Fault> {
    words
        .iter()
        .map(|word| Code::parse(word).map_err(|_| Fault::Damaged))
        .collect()
}

pub(crate) fn said(row: Option<(String,)>) -> Result<String, Fault> {
    row.map(|(word,)| word).ok_or(Fault::Damaged)
}

/// What a function of the database has said; every word but `ok` is a refusal.
pub(crate) fn answer(word: &str) -> Result<(), Fault> {
    let refused = match word {
        "ok" => return Ok(()),
        "signatures" | "first" => StaffError::SignatureNeeded,
        "console" => StaffError::SecondLookMissing,
        "waiting" => StaffError::ChangeWaiting,
        "over" => StaffError::ChangeOver,
        "differs" | "taken" => StaffError::ChangeDiffers,
        "right" | "unlisted" => StaffError::StaffRightMissing,
        "own" => StaffError::OwnRecord,
        "same" => StaffError::SamePerson,
        "conflict" => StaffError::RightsInConflict,
        "inactive" => StaffError::PersonNotActive,
        "unknown" | "unchecked" => StaffError::EmergencyNotPossible,
        "gone" => return Err(Fault::General(GeneralError::NotFound)),
        _ => return Err(Fault::Damaged),
    };
    Err(refused.into())
}

impl<O: Outside> crate::module::Core<O> {
    /// A written reason, sealed for the row that keeps it.
    pub(crate) fn seal_reason(&self, row: RowId, reason: &PersonalText) -> Result<Vec<u8>, Fault> {
        let text = reason.reveal_for(&Shown);
        let place = [row.as_bytes().as_slice(), b"reason"].concat();
        self.secrets.seal(&place, text.as_bytes())
    }

    pub(crate) fn open_reason(&self, row: RowId, sealed: &[u8]) -> Result<PersonalText, Fault> {
        let place = [row.as_bytes().as_slice(), b"reason"].concat();
        Ok(PersonalText::new(self.secrets.open(&place, sealed)?))
    }

    /// Changes of the classes S3 and S4 wait while the watch cannot be reached (STF-038).
    pub(crate) fn watch(&self, class: i16) -> Result<(), Fault> {
        if class >= 3 && !self.outside.watched() {
            return Err(StaffError::ChangeWaiting.into());
        }
        Ok(())
    }
}
