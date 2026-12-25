-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT n.id::text, n.kind, a.party_id, coalesce(i.customer_ref, l.payer_ref),
    coalesce(i.id, n.collection_id::text), coalesce(l.line, 0),
    coalesce(i.reference, l.reference),
    coalesce(i.gross - i.paid - i.credited, greatest(l.amount - l.paid, 0)),
    coalesce(i.currency, c.currency)
FROM business.notice n
LEFT JOIN business.invoice i ON i.id = n.invoice_id
LEFT JOIN business.line l ON l.collection_id = n.collection_id AND l.line = n.line
LEFT JOIN business.collection c ON c.id = n.collection_id
JOIN business.account a ON a.id = coalesce(i.account_id, c.account_id)
-- Nothing leaves for what was paid or cancelled meanwhile.
WHERE NOT n.done AND (n.kind = 'changed'
    OR i.state IN ('sent', 'seen', 'partly_paid', 'overdue')
    OR (c.state = 'open' AND NOT l.removed AND l.paid < l.amount))
ORDER BY n.day, n.id LIMIT 500
