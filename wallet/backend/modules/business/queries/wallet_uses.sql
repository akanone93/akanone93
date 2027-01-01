-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- What is tied to a wallet (WAL-080): its kind, its ID and what frees the wallet.
SELECT x.kind, x.id, x.next FROM (
    SELECT 'order' AS kind, o.account_id AS id, 'business.WithdrawOrder' AS next
    FROM business.orders AS o
    WHERE o.wallet_id = $1 AND o.state IN ('waiting', 'approved', 'executing')
    UNION
    SELECT 'file', f.id, 'business.StopFile' FROM business.file AS f
    WHERE f.source_wallet = $1
        AND f.state IN ('submitted', 'approved', 'scheduled', 'executing')
    UNION
    SELECT 'invoice', i.id, 'business.CancelInvoice' FROM business.invoice AS i
    WHERE i.wallet_id = $1 AND i.state IN ('sent', 'seen', 'partly_paid', 'overdue')
    UNION
    SELECT 'collection', c.account_id, 'business.CloseCollection' FROM business.collection AS c
    WHERE c.wallet_id = $1 AND c.state = 'open'
) AS x ORDER BY x.kind, x.id LIMIT 100
