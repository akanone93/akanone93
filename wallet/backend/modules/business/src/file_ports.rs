// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What payment files need from the virus check, the vault and `movement`. A method that is
//! not joined answers that nobody could be asked, which is never a yes.

use kit_contract::{KeptApproval, Masked};
use kit_db::Work;
use kit_ids::{PartyId, WalletId};
use kit_money::Money;

use crate::{BusinessNameCheck, Taken, Unavailable};

/// What the virus check found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scanned {
    /// Nothing was found.
    Clean,
    /// The file is not accepted.
    Infected,
}

/// One line as read from the file, on its way to the vault. Its texts are harmless for a
/// spreadsheet. It has no `Debug`: it holds personal data.
pub struct RawLine {
    /// Row in the upload.
    pub row: u32,
    /// Account number.
    pub account: String,
    /// Name of the receiver.
    pub name: String,
    /// Reference.
    pub reference: String,
    /// Amount, where it could be read.
    pub amount: Option<Money>,
}

/// A line whose receiver the module already knows: a corrected or a copied line.
#[derive(Clone, Debug)]
pub struct KnownLine {
    /// Row of the line.
    pub row: u32,
    /// `xac_` or `pty_` ID.
    pub target: String,
    /// Amount.
    pub amount: Option<Money>,
    /// The reference in the vault.
    pub reference_ref: Option<String>,
}

/// What the vault and the checks say of one line.
#[derive(Clone, Debug)]
pub struct Payee {
    /// Row in the upload.
    pub row: u32,
    /// `xac_` or `pty_` ID; nothing where the account number is not valid.
    pub target: Option<String>,
    /// The number as it may be shown.
    pub masked: Option<Masked>,
    /// Keyed hash of the bank details.
    pub hash: Option<[u8; 32]>,
    /// The reference, sealed in the vault.
    pub reference_ref: Option<String>,
    /// The answer of the name check.
    pub name_check: BusinessNameCheck,
    /// Above a limit.
    pub over_limit: bool,
    /// A payment of the company outside this file says the same.
    pub paid_recently: bool,
    /// The person that the line names has no wallet: the line is not paid (BUS-052).
    pub no_wallet: bool,
}

/// One item of a container.
#[derive(Clone, Debug)]
pub struct Item {
    /// Its number, which is the row of the line.
    pub row: u32,
    /// `xac_` or `pty_` ID.
    pub target: String,
    /// Amount.
    pub amount: Money,
    /// The reference in the vault.
    pub reference_ref: Option<String>,
}

/// The content of a file that is approved and sent as one.
#[derive(Clone, Debug)]
pub struct Container {
    /// The file, which is also the ID of the container.
    pub file_id: String,
    /// The account that pays.
    pub wallet: WalletId,
    /// Sum of the items.
    pub total: Money,
    /// The items.
    pub items: Vec<Item>,
    /// Salaries: each statement gets the neutral text of the company, which says nothing of
    /// the file or of others, and no message names a salary (BUS-051). Items have no
    /// reference.
    pub neutral_text: bool,
}

/// The price of a container and the hash that every approver confirms.
#[derive(Clone, Debug)]
pub struct Price {
    /// Hash of the content, as 64 hexadecimal characters.
    pub content_hash: String,
    /// All fees.
    pub fee_total: Money,
}

fn silent<'a, T: Send + 'a>() -> Work<'a, T, Unavailable> {
    Box::pin(core::future::ready(Err(Unavailable)))
}

/// Every call gives the same result when it is made again.
pub trait FileWork: Send + Sync {
    /// The virus check.
    fn scan<'a>(&'a self, _file: &'a [u8]) -> Work<'a, Scanned, Unavailable> {
        silent()
    }
    /// Keeps a signed document in the vault under this ID; the same ID again replaces it.
    fn keep_document<'a>(
        &'a self,
        _organisation: PartyId,
        _id: &'a str,
        _document: &'a [u8],
    ) -> Work<'a, (), Unavailable> {
        silent()
    }
    /// The document that the vault keeps for this company under the ID.
    fn read_document<'a>(
        &'a self,
        _organisation: PartyId,
        _id: &'a str,
    ) -> Work<'a, Vec<u8>, Unavailable> {
        silent()
    }
    /// Keeps the personal data of the lines in the vault and checks each line.
    fn take_lines<'a>(
        &'a self,
        _organisation: PartyId,
        _wallet: WalletId,
        _lines: &'a [RawLine],
    ) -> Work<'a, Vec<Payee>, Unavailable> {
        silent()
    }
    /// The checks of lines again, for receivers that are named by ID.
    fn check_known<'a>(
        &'a self,
        _organisation: PartyId,
        _wallet: WalletId,
        _lines: &'a [KnownLine],
    ) -> Work<'a, Vec<Payee>, Unavailable> {
        silent()
    }
    /// `movement.Quote` for all items.
    fn price<'a>(
        &'a self,
        _organisation: PartyId,
        _container: &'a Container,
    ) -> Work<'a, Price, Unavailable> {
        silent()
    }
    /// Whether the account can pay this much now.
    fn covered(
        &self,
        _organisation: PartyId,
        _wallet: WalletId,
        _amount: Money,
    ) -> Work<'_, bool, Unavailable> {
        silent()
    }
    /// Stops the rest of a container. The rows that are named were not sent and never will
    /// be, also if the container arrives again.
    fn cancel_container<'a>(
        &'a self,
        _organisation: PartyId,
        _file_id: &'a str,
    ) -> Work<'a, Vec<u32>, Unavailable> {
        silent()
    }
    /// Invites a person without a wallet by message (BUS-052).
    fn invite(&self, _organisation: PartyId, _person: PartyId) -> Work<'_, (), Unavailable> {
        silent()
    }
    /// `movement.SubmitContainer`, once for each file ID.
    fn submit_container<'a>(
        &'a self,
        _organisation: PartyId,
        _container: &'a Container,
        _approvals: &'a [KeptApproval],
    ) -> Work<'a, Taken, Unavailable> {
        silent()
    }
}

/// The others of payment files before they are joined.
#[derive(Clone, Copy, Debug, Default)]
pub struct UnjoinedFiles;

impl FileWork for UnjoinedFiles {}
