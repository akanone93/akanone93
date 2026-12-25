// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The files and limits that the program gives, and how a table is written.

use core::future::Future;

use kit_contract::{Code, Principal, Token};
use kit_ids::PartyId;

use crate::peers::{Down, PeerFault};

/// The rows of an export as the owner of the data gives them, masked unless personal columns
/// were asked for.
#[derive(Clone, Default)]
pub struct Sheet {
    /// The names of the columns.
    pub header: Vec<String>,
    /// The rows.
    pub rows: Vec<Vec<String>>,
    /// How many persons they concern.
    pub persons: u32,
}

impl core::fmt::Debug for Sheet {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Sheet")
            .field("rows", &self.rows.len())
            .finish_non_exhaustive()
    }
}

/// Files, their limits and the counter of a branch.
pub trait Files: Send + Sync {
    /// The rows of an export of this kind.
    fn rows(
        &self,
        pass: &Principal,
        kind: &Code,
        filters: &[Code],
        personal: bool,
    ) -> impl Future<Output = Result<Sheet, PeerFault>> + Send;

    /// The class of a signed change.
    fn change_class(
        &self,
        pass: &Principal,
        change: &str,
    ) -> impl Future<Output = Result<i16, Down>> + Send;

    /// The prepared file of a bulk action: one line `subject,party` for each row.
    fn bulk_file(
        &self,
        pass: &Principal,
        file: &str,
    ) -> impl Future<Output = Result<Vec<u8>, PeerFault>> + Send;

    /// Whether the code from the app of the customer, or the number of the document that was
    /// compared, is right for this customer.
    fn presence(
        &self,
        pass: &Principal,
        party: PartyId,
        method: &'static str,
        value: &Token,
    ) -> impl Future<Output = Result<bool, PeerFault>> + Send;

    /// Whether this action is assisted service that needs the customer present.
    fn needs_presence(&self, pass: &Principal, action: &str) -> bool;

    /// `ops.exportMaxRows`.
    fn export_max_rows(&self) -> u32;

    /// `ops.exportFileLifetime`, in seconds.
    fn export_lifetime_seconds(&self) -> u32;

    /// `ops.bulkMaxRows`.
    fn bulk_max_rows(&self) -> u32;

    /// `staff.personsStep`.
    fn persons_step(&self) -> u32;
}

/// One cell of a table: quoted, and never read as a formula.
fn cell(text: &str) -> String {
    let formula = text.starts_with(['=', '+', '-', '@', '\t', '\r', '\n']);
    let guard = if formula { "'" } else { "" };
    format!("\"{guard}{}\"", text.replace('"', "\"\""))
}

pub(crate) fn table(sheet: &Sheet, person: &str, at: &str) -> Vec<u8> {
    let line = |cells: &[String]| {
        let cells: Vec<String> = cells.iter().map(|c| cell(c)).collect();
        cells.join(",") + "\r\n"
    };
    let mark = ["exported_by", person, "at_ms", at].map(str::to_owned);
    let mut out = line(&mark) + &line(&sheet.header);
    out.extend(sheet.rows.iter().map(|row| line(row)));
    out.into_bytes()
}

pub(crate) fn base64(bytes: &[u8]) -> String {
    const SIGNS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let mut four = [0_u8; 4];
        for (to, from) in four.iter_mut().skip(1).zip(chunk) {
            *to = *from;
        }
        let all = u32::from_be_bytes(four);
        for (place, shift) in [18_u32, 12, 6, 0].into_iter().enumerate() {
            let index = usize::try_from((all >> shift) & 63).unwrap_or(0);
            let used = place <= chunk.len();
            let sign = SIGNS.get(index).copied().filter(|_| used);
            out.push(sign.map_or('=', char::from));
        }
    }
    out
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .flat_map(|byte| [byte >> 4, byte & 15])
        .filter_map(|half| char::from_digit(u32::from(half), 16))
        .collect()
}
