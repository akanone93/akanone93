// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the tests of the behaviour share.

use kit_contract::{Refusal, Refused};
use kit_ids::{Instant, MerchantId, PartyId};
use merchants::{MerchantError, Moved, Sale, Stand};
use serde_json::{Value, json};

use crate::seed::{CODE, MERCHANT, SHOP, TILL, moment, movement, now, reference};
use crate::world::World;

/// A sale at the till of the samples.
pub(crate) fn sale(code: Option<&str>, amount: i64, stand: Stand) -> Sale {
    let at_till = code.is_none_or(|code| code.starts_with("qrc_"));
    Sale {
        merchant: MerchantId::parse(MERCHANT).unwrap(),
        shop: SHOP.to_owned(),
        till: at_till.then(|| TILL.to_owned()),
        code: code.map(str::to_owned),
        method: None,
        key: None,
        amount,
        tip: 0,
        fee: 10,
        tax: 2,
        currency: "ETB".to_owned(),
        reference: Some(reference(1)),
        payer: Some(PartyId::parse("pty_01jv000000e00800000000000z").unwrap()),
        stand,
        started_at: now(),
    }
}

/// The code of a refusal of a function that is no operation.
pub(crate) fn told<T>(done: Result<T, Refusal<MerchantError>>) -> Result<T, String> {
    done.map_err(|refusal| Refused::from(refusal).failure.code().to_string())
}

impl World {
    /// `movement` says how this movement stands.
    pub(crate) async fn moves(&self, number: u32, sale: Sale) -> Result<(), String> {
        let id = movement(number);
        self.outside
            .state()
            .moved
            .insert(id.to_string(), Moved::Sale(Box::new(sale)));
        told(self.module.movement_ended(&mut self.context(), id).await)
    }

    pub(crate) async fn claims(&self, number: u32, sale: &Sale) -> Result<(), String> {
        told(
            self.module
                .claim(&mut self.context(), movement(number), sale)
                .await,
        )
    }

    pub(crate) async fn tends(&self) -> bool {
        self.module.tend(&mut self.context()).await.is_ok()
    }

    /// So many seconds after the time of the tests.
    pub(crate) fn later(&self, seconds: i64) {
        self.clock.set(Instant::parse(&moment(seconds)).unwrap());
    }

    /// The state of the merchant of the samples.
    pub(crate) fn standing(&self) -> String {
        self.db.ask(&format!(
            "SELECT state FROM merchants.merchant WHERE id = '{MERCHANT}'"
        ))
    }

    /// How many events of this name were published.
    pub(crate) fn published(&self, name: &str) -> usize {
        // Each event names the owner, and the seller only where a payment came to the till.
        let strange = self.db.ask(
            "SELECT count(*) FROM merchants.kit_outbox AS o JOIN merchants.merchant AS m
                ON m.id = o.data::jsonb->>'merchantId'
             WHERE NOT o.data::jsonb->'partyIds' ? m.party_id OR EXISTS (
                SELECT FROM jsonb_array_elements_text(o.data::jsonb->'partyIds') AS t (party)
                WHERE t.party <> m.party_id AND NOT EXISTS (
                    SELECT FROM merchants.person_access AS a WHERE a.merchant_row = m.row_id
                        AND a.party_id = t.party AND (a.role = 'owner'
                            OR o.kind = 'merchant.paymentReceived.v1')))",
        );
        assert_eq!(strange, "0", "an event tells the wrong people");
        let count = self.db.ask(&format!(
            "SELECT count(*) FROM merchants.kit_outbox WHERE kind = 'merchant.{name}.v1'"
        ));
        count.parse().unwrap()
    }

    /// What was asked of the other modules, with this in it.
    pub(crate) fn asked(&self, part: &str) -> usize {
        self.outside
            .state()
            .calls
            .iter()
            .filter(|call| call.contains(part))
            .count()
    }

    /// The state that a change names.
    pub(crate) fn etag(&self) -> String {
        self.db
            .ask("SELECT etag FROM merchants.merchant ORDER BY row_id LIMIT 1")
    }
}

/// The static code of the till.
pub(crate) const STATIC: Option<&str> = Some(CODE);

pub(crate) fn refund(amount: i64) -> Value {
    json!({"merchantId": MERCHANT, "paymentId": crate::seed::PAID, "reasonCode": "goods_returned",
        "amount": crate::stage::money(amount)})
}
