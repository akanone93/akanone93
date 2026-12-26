// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Rows of a later moment: accesses, codes and payments that a test starts from.

use kit_contract::testing::{COMPANY, OTHER_PERSON, PERSON};

use crate::others::SHOP;
use crate::world::{NUMBER, World, id};

impl World {
    /// What the samples of offers and points start from: terms in `configuration`, two
    /// running offers, a rate and 500 open points of the person.
    pub(crate) fn campaigns(&self) {
        {
            let mut said = self.others.said();
            said.terms
                .insert("sample.code".to_owned(), crate::offers::cashback(10));
            said.rate = Some(crate::points::rate());
        }
        self.offer_row("0a");
        self.offer_row("0b");
        self.lot("0a", 500, "1 year");
    }

    pub(crate) fn offer_row(&self, end: &str) {
        let (offer, staff, other) = (id("ofr", end), id("stf", "0m"), id("stf", "0n"));
        let partner = id("ptn", "0a");
        self.seed(
            "market.offer",
            &format!(
                "INSERT INTO market.offer (id, partner_id, terms_ref, revision, state, tags,
                    starts_at, ends_at, currency, budget, person_count, person_amount,
                    movement_type, amount_currency, min_amount, benefit, value, part_allowed,
                    hold_days, approved_by, approved_second, changed_by, cause_id)
                 VALUES ('{offer}', '{partner}', 'sample.code', 1, 'open', '{{}}',
                    '2020-01-01', '2099-01-01', 'XAF', 10000, 100, 100000, 'merchant_payment',
                    'XAF', 0, 'cashback', 10, false, 14, '{staff}', '{other}', '{staff}',
                    gen_random_uuid())"
            ),
        );
    }

    /// An offer of the first partner whose benefit is a coupon, with this common code.
    pub(crate) fn coupon_offer(
        &self,
        end: &str,
        code: &str,
        discount: i64,
        borne_by: &str,
        uses: u32,
    ) {
        self.offer_row(end);
        let offer = id("ofr", end);
        let hash = crate::others::keyed(code);
        let hash = hash.as_str();
        self.seed(
            "market.offer",
            &format!(
                "UPDATE market.offer SET benefit = 'coupon', value = {discount},
                    coupon_kind = 'common', coupon_uses = {uses}, coupon_per_person = 5,
                    coupon_from = '2020-01-01', coupon_to = '2099-01-01',
                    borne_by = '{borne_by}' WHERE id = '{offer}'"
            ),
        );
        self.seed(
            "market.coupon",
            &format!(
                "INSERT INTO market.coupon (code_hash, offer_id, kind, uses_total, uses_left,
                    cause_id)
                 VALUES ('{hash}', '{offer}', 'common', {uses}, {uses}, gen_random_uuid())"
            ),
        );
    }

    /// Open points of the person that end after this interval.
    pub(crate) fn lot(&self, end: &str, points: i64, lasts: &str) {
        let lot = id("mov", &format!("p{}", &end[1..]));
        self.seed(
            "market.points_lot",
            &format!(
                "INSERT INTO market.points_lot (id, party_id, currency, earned, remaining,
                    state, expires_at, cause_id)
                 VALUES ('{lot}', '{PERSON}', 'XPA', {points}, {points}, 'open',
                    transaction_timestamp() + interval '{lasts}', gen_random_uuid())"
            ),
        );
    }

    /// An access of the person to the first partner that is already exchanged, and one code
    /// `tok-1` of it that is not yet used.
    pub(crate) fn granted(&self) {
        let (partner, app) = (id("ptn", "0a"), id("mna", "0a"));
        let number = NUMBER;
        self.seed(
            "market.access",
            &format!(
                "INSERT INTO market.access (party_id, partner_id, customer_no, cause_id)
                 VALUES ('{PERSON}', '{partner}', '{number}', gen_random_uuid())"
            ),
        );
        self.seed(
            "market.access_scope",
            &format!(
                "INSERT INTO market.access_scope (party_id, partner_id, mini_app_id, scope,
                    consent_ref, exchanged_at, cause_id)
                 VALUES ('{PERSON}', '{partner}', '{app}', 'name', 'cns.name',
                    transaction_timestamp(), gen_random_uuid())"
            ),
        );
        self.seed(
            "market.access_code",
            &format!(
                "INSERT INTO market.access_code (code_hash, party_id, partner_id, mini_app_id,
                    version, scopes, request_key, content, expires_at, cause_id)
                 VALUES (encode(sha256('tok-1'), 'hex'), '{PERSON}', '{partner}', '{app}', 1,
                    '{{name}}', '00000000-0000-4000-8000-000000000999', repeat('a', 64),
                    transaction_timestamp() + interval '1 hour', gen_random_uuid())"
            ),
        );
    }

    /// Currency, limits, fee code and shop of the first two partners.
    pub(crate) fn with_limits(&self, payment: i64) {
        self.seed(
            "market.partner",
            &format!(
                "UPDATE market.partner SET currency = 'XAF', limit_payment = {payment},
                    limit_day = 200000, limit_mandate = 50000, fee_code = 'partner.share',
                    shop_id = '{SHOP}'"
            ),
        );
    }

    /// Two requests of the first partner, `req_…0a` and `req_…0b`, of 500 each, in this
    /// state; a paid one belongs to the person.
    pub(crate) fn payments(&self, state: &str) {
        self.with_limits(100_000);
        let (partner, app) = (id("ptn", "0a"), id("mna", "0a"));
        let paid = state == "paid";
        if paid {
            self.seed(
                "market.access",
                &format!(
                    "INSERT INTO market.access (party_id, partner_id, customer_no, cause_id)
                     VALUES ('{PERSON}', '{partner}', '{NUMBER}', gen_random_uuid())"
                ),
            );
        }
        for end in ["0a", "0b"] {
            let (request, movement) = (id("req", end), id("mov", end));
            let submitted = if paid {
                format!(
                    "'{PERSON}', '{movement}', transaction_timestamp(), transaction_timestamp()"
                )
            } else {
                "NULL, NULL, NULL, NULL".to_owned()
            };
            self.seed(
                "market.payment_request",
                &format!(
                    "INSERT INTO market.payment_request (id, partner_id, mini_app_id, currency,
                        amount, reference, state, expires_at, party_id, movement_id,
                        submitted_at, finished_at, cause_id)
                     VALUES ('{request}', '{partner}', '{app}', 'XAF', 500, 'ref-{end}',
                        '{state}', transaction_timestamp() + interval '15 minutes', {submitted},
                        gen_random_uuid())"
                ),
            );
        }
    }

    /// The same for a second person and a second code, `tok-2`.
    pub(crate) fn granted_to_another(&self) {
        let (partner, app) = (id("ptn", "0a"), id("mna", "0a"));
        let number = "b".repeat(26);
        for (table, statement) in [
            (
                "market.access",
                format!(
                    "INSERT INTO market.access (party_id, partner_id, customer_no,
                        deletion_state, deletion_asked_at, deletion_due_at, cause_id)
                     SELECT '{OTHER_PERSON}', partner_id, '{number}', deletion_state,
                        deletion_asked_at, deletion_due_at, gen_random_uuid()
                     FROM market.access"
                ),
            ),
            (
                "market.access_scope",
                format!(
                    "INSERT INTO market.access_scope (party_id, partner_id, mini_app_id, scope,
                        consent_ref, exchanged_at, cause_id)
                     VALUES ('{OTHER_PERSON}', '{partner}', '{app}', 'name', 'cns.name',
                        transaction_timestamp(), gen_random_uuid())"
                ),
            ),
            (
                "market.access_code",
                format!(
                    "INSERT INTO market.access_code (code_hash, party_id, partner_id,
                        mini_app_id, version, scopes, request_key, content, expires_at, cause_id)
                     VALUES (encode(sha256('tok-2'), 'hex'), '{OTHER_PERSON}', '{partner}',
                        '{app}', 1, '{{name}}', '00000000-0000-4000-8000-000000000998',
                        repeat('a', 64), transaction_timestamp() + interval '1 hour',
                        gen_random_uuid())"
                ),
            ),
        ] {
            self.seed(table, &statement);
        }
    }

    /// Lets the calling organisation be the partner `0g` from now on.
    pub(crate) fn as_second_partner(&self) {
        let set = |party: &str, end: &str| {
            let partner = id("ptn", end);
            format!("UPDATE market.partner SET party_id = '{party}' WHERE id = '{partner}'")
        };
        let spare = id("pty", "0z");
        self.seed("market.partner", &set(&spare, "0a"));
        self.seed("market.partner", &set(COMPANY, "0g"));
    }

    /// Two mandates of the person at the first partner, `mnd_…0a` and `mnd_…0b`, for this much
    /// each charge and 1,000 a month.
    pub(crate) fn mandates(&self, per_charge: i64) {
        self.with_limits(100_000);
        let (partner, app) = (id("ptn", "0a"), id("mna", "0a"));
        for end in ["0a", "0b"] {
            let mandate = id("mnd", end);
            self.seed(
                "market.mandate",
                &format!(
                    "INSERT INTO market.mandate (id, party_id, partner_id, mini_app_id,
                        approval_ref, currency, max_per_charge, max_per_period, period, valid_to,
                        state, cause_id)
                     VALUES ('{mandate}', '{PERSON}', '{partner}', '{app}',
                        'apr_01jv000000e00800000000000f', 'XAF', {per_charge}, 1000,
                        'month', transaction_timestamp() + interval '1 year', 'active',
                        gen_random_uuid())"
                ),
            );
        }
    }
}
