-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE cards.cash_order AS o SET movement_id = n.movement_id, number = n.number,
    code_hash = n.code_hash, asked_ms = n.asked_ms, state = n.state, given_minor = n.given_minor,
    money = n.money, next_ms = n.next_ms
FROM jsonb_populate_record(NULL::cards.cash_order, $2::text::jsonb) AS n
WHERE o.id = $1::text::uuid
