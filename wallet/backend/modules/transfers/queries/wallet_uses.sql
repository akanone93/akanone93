-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- What is tied to a wallet (WAL-080): its kind, its ID and what frees the wallet.
SELECT x.kind, x.id, x.next FROM (
    SELECT 'schedule' AS kind, s.id, 'transfer.CancelSchedule' AS next
    FROM transfer.schedule AS s
    WHERE s.source_wallet_id = $1 AND s.state IN ('active', 'paused')
    UNION ALL
    SELECT 'request', r.id, 'transfer.CancelRequest' FROM transfer.money_request AS r
    WHERE r.requester_wallet_id = $1 AND r.state = 'open'
) AS x ORDER BY x.kind, x.id LIMIT 100
