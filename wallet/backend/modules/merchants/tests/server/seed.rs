// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Fixed values of the situations.

use kit_contract::testing::PERSON;
use kit_contract::{FilePart, Wire};
use kit_ids::{
    Instant, MovementId, MovementReference, PartyId, QuoteId, SeededRandom, WalletId, WebBase,
};
use merchants::{BatchAsk, Batches, Category, PaperRule, RiskValues, Values};
use serde_json::json;

pub(crate) const NOW: i64 = 1_796_116_504_120;
/// The signed-in person of the samples, owner of the merchant.
pub(crate) const ME: &str = PERSON;
/// Somebody who works in the shop.
pub(crate) const CASHIER: &str = "pty_01jv000000e00800000000000e";
/// A manager of the shop.
pub(crate) const MANAGER: &str = "pty_01jv000000e00800000000000f";
/// The owner of another merchant.
pub(crate) const RIVAL: &str = "pty_01jv000000e00800000000000r";
pub(crate) const MERCHANT: &str = "mer_01jv000000e00800000000000m";
pub(crate) const SHOP: &str = "sto_01jv000000e00800000000000s";
pub(crate) const TILL: &str = "til_01jv000000e00800000000000t";
pub(crate) const CODE: &str = "qrc_01jv000000e00800000000000q";
/// A code for one amount.
pub(crate) const ONCE: &str = "qrc_01jv000000e00800000000000v";
pub(crate) const LINK: &str = "lnk_01jv000000e00800000000000n";
/// A payment at an online shop.
pub(crate) const ORDER: &str = "lnk_01jv000000e00800000000000w";
pub(crate) const NUMBER: &str = "20000011";
pub(crate) const APPLICATION: &str = "app_01jv000000e00800000000000a";
pub(crate) const SHIFT: &str = "00000000-0000-4000-8000-0000000000a1";
pub(crate) const NOTICE: &str = "00000000-0000-4000-8000-0000000000a2";
pub(crate) const KEY: &str = "00000000-0000-4000-8000-0000000000a3";
pub(crate) const WEBHOOK: &str = "00000000-0000-4000-8000-0000000000a4";
/// The first sale of the situations; its ID follows from its name.
pub(crate) const PAID: &str = "00000000-0000-4000-8000-0000000000a5";

pub(crate) fn now() -> Instant {
    Instant::from_unix_millis(NOW).unwrap()
}

/// So many seconds after the time of the tests, or before it.
pub(crate) fn moment(seconds: i64) -> String {
    let at = Instant::from_unix_millis(NOW + seconds * 1000).unwrap();
    at.to_string()
}

pub(crate) fn party() -> PartyId {
    PartyId::parse(ME).unwrap()
}

pub(crate) fn wallet() -> WalletId {
    WalletId::parse("wal_01jv000000e00800000000000w").unwrap()
}

pub(crate) fn quote() -> QuoteId {
    QuoteId::parse("qte_01jv000000e00800000000000q").unwrap()
}

pub(crate) fn movement(number: u32) -> MovementId {
    MovementId::parse(&format!("mov_01jv000000e0080000000000{number:02}")).unwrap()
}

/// The reference of the payment with this number.
pub(crate) fn reference(number: u32) -> String {
    MovementReference::new(&SeededRandom::new(u64::from(number))).to_string()
}

pub(crate) fn file(content: &str) -> FilePart {
    let head = json!({
        "kind": "poster", "mediaType": "application/pdf", "sizeBytes": content.len().to_string(),
        "sha256": "0".repeat(64),
    });
    FilePart::accept(json!({"position": 0, "content": "cG9zdGVy", "head": head})).unwrap()
}

pub(crate) fn batches(ask: &BatchAsk) -> Batches {
    let money = |minor: i64| json!({"currencyCode": "ETB", "minorUnits": minor.to_string()});
    let batch = json!({
        "batchId": "stb_01jv000000e00800000000000b", "businessDate": "2026-12-01",
        "gross": money(1000), "fees": money(10), "taxes": money(2), "refunds": money(0),
        "payout": money(988), "state": "paid",
    });
    let line = json!({
        "movementId": movement(1).to_string(), "reference": reference(1),
        "gross": money(1000), "fee": money(10), "tax": money(2), "net": money(988),
    });
    Batches {
        batches: vec![merchants::MerchantBatch::accept(batch).unwrap()],
        lines: ask
            .batch
            .iter()
            .map(|_| merchants::MerchantBatchLine::accept(line.clone()).unwrap())
            .collect(),
        next: None,
    }
}

pub(crate) fn values() -> Values {
    let category = |code: &str, restricted, papers| Category {
        code: code.to_owned(),
        restricted,
        papers,
    };
    Values {
        categories: vec![
            category("5411", false, 0),
            category("5812", false, 0),
            category("7995", true, 1),
        ],
        reserved_names: vec!["Example Bank".to_owned()],
        contract_version: "v1".to_owned(),
        settles_at_once: true,
        shops_max: 3,
        tills_max: 3,
        shift_seconds: 57_600,
        code_seconds: 300,
        link_seconds: 7_776_000,
        presented_max: Some(50_000),
        receipts: PaperRule::Free,
        credit_notes: PaperRule::Free,
        refund_seconds: 2_592_000,
        price_list_max: 2,
        new_seconds: 604_800,
        dispute_ratio_ppm: 10_000,
        dispute_least: 3,
        risk: RiskValues {
            growth_floor: 100_000,
            growth_times: 5,
            refund_floor: 100_000,
            refund_share_ppm: 300_000,
        },
        evidence_seconds: 604_800,
        key_overlap_seconds: 604_800,
        webhook_schedule: vec![60, 300],
        notice_seconds: 2_592_000,
        ussd_history: 5,
        page: 2,
        zone: "Africa/Addis_Ababa".to_owned(),
        country: "ET".to_owned(),
        town: "Town".to_owned(),
        web: WebBase::parse("https://pay.example.test/").unwrap(),
        national: Vec::new(),
    }
}
