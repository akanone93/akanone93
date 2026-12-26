-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH page AS (SELECT p.movement_id, p.account_id, p.amount, p.currency, p.reference, p.received_at
    FROM business.payment p
    WHERE p.account_id = $1 AND p.wallet_id = ANY ($2) AND p.movement_id > coalesce(CASE WHEN $3 ~ '^mov_' THEN $3 END, '')
        AND p.invoice_id IS NULL AND p.collection_id IS NULL AND p.returned_at IS NULL
    ORDER BY p.movement_id LIMIT 101),
shown AS (SELECT movement_id, amount, currency, reference, received_at FROM page
    ORDER BY movement_id LIMIT 100),
-- Open invoices with the same amount, or a reference that differs in at most two places.
open_items AS (SELECT i.id, i.currency, i.gross - i.paid - i.credited AS open, i.reference
    FROM business.invoice i WHERE i.account_id = $1 AND i.wallet_id = ANY ($2)
        AND i.state IN ('sent', 'seen', 'partly_paid', 'overdue')
    -- A line of a collection is named by its payer.
    UNION ALL
    SELECT l.payer_ref, c.currency, l.amount - l.paid, l.reference FROM business.collection c
    JOIN business.line l ON l.collection_id = c.id
    WHERE c.account_id = $1 AND c.wallet_id = ANY ($2) AND c.state = 'open' AND NOT l.removed
        AND l.paid < l.amount)
SELECT jsonb_strip_nulls(jsonb_build_object('payments', coalesce((SELECT jsonb_agg(
        jsonb_build_object('movementId', s.movement_id,
            'amount', business.money(s.currency, s.amount),
            'reference', CASE WHEN s.reference ~ '^[A-Za-z0-9_.~=-]{1,100}$' THEN s.reference END,
            'receivedAt', to_char(s.received_at AT TIME ZONE 'UTC',
                'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
            'closeItems', (SELECT coalesce(jsonb_agg(c.id), '[]'::jsonb) FROM (
                SELECT o.id FROM open_items o WHERE o.currency = s.currency
                    AND (o.open = s.amount OR (length(o.reference) = length(s.reference)
                        AND (SELECT count(*) FROM generate_series(1, 12) AS n
                            WHERE substr(o.reference, n, 1) <> substr(s.reference, n, 1)) <= 2))
                ORDER BY o.id LIMIT 5) AS c))
        ORDER BY s.movement_id) FROM shown s), '[]'::jsonb),
    'nextPageToken', CASE WHEN (SELECT count(*) FROM page) > 100
        THEN (SELECT max(movement_id) FROM shown) END,
    'asOf', to_char(transaction_timestamp() AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"')))::text
