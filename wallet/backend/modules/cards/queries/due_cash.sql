-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT o.id::text FROM cards.cash_order AS o
WHERE o.money <> 'done' AND o.next_ms <= $1 ORDER BY o.next_ms, o.id LIMIT 200
