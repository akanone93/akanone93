-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH page AS (SELECT i AS item, i.id FROM business.invoice i
    WHERE i.account_id = $1 AND i.wallet_id = ANY ($2) AND i.id > coalesce(CASE WHEN $4 ~ '^inv_' THEN $4 END, '')
        AND ($3::text IS NULL OR i.state = $3)
    ORDER BY i.id LIMIT 101),
shown AS (SELECT item, id FROM page ORDER BY id LIMIT 100),
-- Open amounts that are past their date, by age in bands of 30 days; the last is older.
aged AS (SELECT least((business.today() - i.due_date - 1) / 30, 3) AS band,
        sum(i.gross - i.paid - i.credited)::bigint AS open
    FROM business.invoice i WHERE i.account_id = $1 AND i.wallet_id = ANY ($2)
        AND i.state IN ('sent', 'seen', 'partly_paid', 'overdue') AND i.due_date < business.today()
    GROUP BY 1)
SELECT jsonb_strip_nulls(jsonb_build_object('invoices', coalesce((SELECT jsonb_agg(
        business.invoice_json(s.item) ORDER BY s.id) FROM shown s), '[]'::jsonb),
    'aging', (SELECT jsonb_agg(coalesce(a.open, 0)::text ORDER BY b.band)
        FROM generate_series(0, 3) AS b(band) LEFT JOIN aged a ON a.band = b.band),
    'nextPageToken', CASE WHEN (SELECT count(*) FROM page) > 100
        THEN (SELECT max(id) FROM shown) END,
    'asOf', to_char(transaction_timestamp() AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"')))::text
