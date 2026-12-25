-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO cards.authorisation (id, card_id, connector, processor_ref, request_hash, channel, category, country, amount_minor, amount_currency, billing_minor, currency, reversed_minor, state, reason, movement_id, single_use, day, month, deadline_ms, decided_ms, void_unsent, told, hold_expires_ms, stand_in, cleared_minor, prebooked_minor, merchant_ref, merchant_label)
SELECT n.id, n.card_id, n.connector, n.processor_ref, n.request_hash, n.channel, n.category, n.country, n.amount_minor, n.amount_currency, n.billing_minor, n.currency, n.reversed_minor, n.state, n.reason, n.movement_id, n.single_use, n.day, n.month, n.deadline_ms, n.decided_ms, n.void_unsent, n.told, n.hold_expires_ms, n.stand_in, n.cleared_minor, n.prebooked_minor, n.merchant_ref, n.merchant_label
FROM jsonb_populate_record(NULL::cards.authorisation, $1::text::jsonb
    || jsonb_build_object('request_hash', sha256(convert_to($2, 'UTF8')))) AS n
