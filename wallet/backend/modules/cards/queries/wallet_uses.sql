-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- What is tied to a wallet (WAL-080): its kind, its ID and what frees the wallet.
SELECT x.kind, x.id, x.next FROM (
    SELECT 'card' AS kind, c.id, 'card.Cancel' AS next FROM cards.card AS c
    WHERE c.funding_ref = $1 AND c.state NOT IN ('replaced', 'cancelled', 'expired')
    UNION ALL
    SELECT 'topup', t.id::text, 'wait' FROM cards.topup AS t
    WHERE t.wallet = $1 AND t.state IN ('prepared', 'taking')
    UNION ALL
    SELECT 'cash', o.id::text, 'card.CancelCash' FROM cards.cash_order AS o
    WHERE o.wallet = $1 AND o.money <> 'done'
) AS x ORDER BY x.kind, x.id LIMIT 100
