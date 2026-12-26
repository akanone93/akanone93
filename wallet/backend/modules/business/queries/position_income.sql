-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- What is still open on invoices and collections: account, wallet, currency, days from today.
SELECT i.account_id, i.wallet_id, i.currency, (i.due_date - business.today())::integer,
    (i.gross - i.paid - i.credited)::bigint, 'invoice'
FROM business.invoice i WHERE i.state IN ('sent', 'seen', 'partly_paid', 'overdue')
    AND ($1::text IS NULL OR i.account_id = $1)
UNION ALL
SELECT c.account_id, c.wallet_id, c.currency,
    coalesce(c.due_date - business.today(), 0)::integer, (l.amount - l.paid)::bigint, 'line'
FROM business.collection c JOIN business.line l ON l.collection_id = c.id
WHERE c.state = 'open' AND NOT l.removed AND l.paid < l.amount
    AND ($1::text IS NULL OR c.account_id = $1)
LIMIT 100000
