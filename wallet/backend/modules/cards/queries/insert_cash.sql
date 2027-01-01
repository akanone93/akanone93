-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO cards.cash_order (id, party_id, wallet, currency, amount_minor, total_minor,
    quote_id, ends_ms, created_ms, state, money, next_ms)
SELECT n.id, n.party_id, n.wallet, n.currency, n.amount_minor, n.total_minor, n.quote_id,
    n.ends_ms, n.created_ms, n.state, n.money, n.next_ms
FROM jsonb_populate_record(NULL::cards.cash_order, $1::text::jsonb) AS n
