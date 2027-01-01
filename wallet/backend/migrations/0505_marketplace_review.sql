-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- What waits for the queue `partner_review` of staff (MKT-002). It is written with the reason in
-- one transaction and delivered afterwards, at least once: no other program is asked inside a
-- transaction (ARC-024).
CREATE TABLE market.review_item (
    partner_id text PRIMARY KEY REFERENCES market.partner (id),
    party_id text NOT NULL CHECK (party_id ~ '^pty_[0-9a-hjkmnp-tv-z]{26}$'),
    state text NOT NULL DEFAULT 'waiting' CHECK (state IN ('waiting', 'queued')),
    since timestamptz NOT NULL DEFAULT date_trunc('milliseconds', transaction_timestamp()),
    cause_id uuid NOT NULL
);
CREATE INDEX review_item_waiting ON market.review_item (since, partner_id) WHERE state = 'waiting';
SELECT kit.keep('market.review_item', 'state');
