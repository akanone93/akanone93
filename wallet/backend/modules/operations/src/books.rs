// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The port to the money: the accounts as the ledger knows them and the module `movement`,
//! which alone books. This module never writes an entry of the ledger (`OPS-060`).

use core::future::Future;

use kit_contract::{Code, EntityRef, Principal};
use kit_ids::{MovementId, PartyId, StaffChangeId};
use kit_money::Currency;

use crate::AdjustmentLine;
use crate::peers::{ActFault, Down, PeerFault};

/// An account of one line: what it is and how the journal would change its balance.
#[derive(Debug, Clone)]
pub struct Account {
    /// Its ledger code, such as `2000`.
    pub code: String,
    /// The customer it belongs to; `None` for an account of the institution.
    pub party: Option<PartyId>,
    /// The available balance now, in minor units.
    pub before: i64,
    /// The available balance after the whole journal.
    pub after: i64,
    /// Whether the account may be overdrawn.
    pub may_overdraw: bool,
}

/// The journal that will be posted, in the one written form that is signed (`OPS-062`).
#[must_use]
pub fn journal(
    id: &str,
    currency: Currency,
    reason: &str,
    case: &str,
    lines: &[AdjustmentLine],
) -> Vec<u8> {
    let lines: Vec<serde_json::Value> = lines
        .iter()
        .map(|line| serde_json::json!([line.account, line.debit, line.amount]))
        .collect();
    serde_json::json!([id, currency.code(), reason, case, lines])
        .to_string()
        .into_bytes()
}

/// What the module asks about money, and the one way it moves it.
pub trait Books: Send + Sync {
    /// The account of each line, in the order of the lines.
    fn accounts(
        &self,
        pass: &Principal,
        currency: Currency,
        lines: &[AdjustmentLine],
    ) -> impl Future<Output = Result<Vec<Account>, PeerFault>> + Send;

    /// The return, refund or reversal that settles the subject of the case, if one fits
    /// (`OPS-065`).
    fn better_correction(
        &self,
        pass: &Principal,
        case: &str,
        evidence: &[EntityRef],
    ) -> impl Future<Output = Result<Option<Code>, Down>> + Send;

    /// Whether the evidence names a proof difference of the ledger (`LED-063`).
    fn proof_difference(
        &self,
        pass: &Principal,
        evidence: &[EntityRef],
    ) -> impl Future<Output = Result<bool, Down>> + Send;

    /// Whether the case of another module exists.
    fn case_exists(
        &self,
        pass: &Principal,
        case: &str,
    ) -> impl Future<Output = Result<bool, Down>> + Send;

    /// Opens the change over exactly this journal; the same key gives the same change.
    fn open_adjustment(
        &self,
        pass: &Principal,
        journal: &[u8],
        class: i16,
        key: &str,
    ) -> impl Future<Output = Result<StaffChangeId, PeerFault>> + Send;

    /// Submits the movement of the type `adjustment`. `movement` checks every signature of
    /// the change over the journal; one key gives one movement.
    fn post(
        &self,
        pass: &Principal,
        journal: &[u8],
        change: &str,
        key: &str,
    ) -> impl Future<Output = Result<MovementId, ActFault>> + Send;

    /// SHA-256.
    fn digest(&self, bytes: &[u8]) -> [u8; 32];

    /// `ops.adjustmentLimit`; `None` if it is not known, which needs the third signature.
    fn adjustment_limit(&self, currency: Currency) -> Option<i64>;

    /// `staff.moneyStep`; `None` if it is not known, which makes the class `S3`.
    fn money_step(&self, currency: Currency) -> Option<i64>;

    /// `ops.adjustmentPairs` as in force: debit code, credit code.
    fn adjustment_pairs(&self) -> Vec<(String, String)>;

    /// `ops.amountTries`.
    fn amount_tries(&self) -> u32;

    /// `staff.changeLife`, in seconds.
    fn change_life_seconds(&self) -> u32;
}
