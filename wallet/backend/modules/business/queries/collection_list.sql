-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH page AS (SELECT c AS item, c.id::text AS key FROM business.collection c
    WHERE c.account_id = $1 AND c.wallet_id = ANY ($2) AND c.id::text > coalesce(CASE WHEN $3 ~ '^[0-9a-f-]{36}$' THEN $3 END, '')
    ORDER BY c.id::text LIMIT 101),
shown AS (SELECT item, key FROM page ORDER BY key LIMIT 100)
SELECT jsonb_strip_nulls(jsonb_build_object('collections', coalesce((SELECT jsonb_agg(
        business.collection_json(s.item) ORDER BY s.key) FROM shown s), '[]'::jsonb),
    'nextPageToken', CASE WHEN (SELECT count(*) FROM page) > 100
        THEN (SELECT max(key) FROM shown) END,
    'asOf', to_char(transaction_timestamp() AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"')))::text
