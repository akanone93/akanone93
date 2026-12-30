-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH page AS (SELECT a.id, a.mode, a.state FROM business.account a
    WHERE ($1::text IS NULL OR a.state = $1) AND ($2::text IS NULL OR a.mode = $2)
        AND ($3::text IS NULL OR a.region_code = $3) AND a.id > coalesce($4, '')
    ORDER BY a.id LIMIT 101),
shown AS (SELECT id, mode, state FROM page ORDER BY id LIMIT 100),
counted AS (SELECT m.account_id, count(*) AS users FROM business.member m
    JOIN shown s ON s.id = m.account_id
    WHERE m.state IN ('invited', 'active', 'suspended') GROUP BY m.account_id)
SELECT jsonb_strip_nulls(jsonb_build_object('accounts', coalesce((SELECT jsonb_agg(
        jsonb_build_object('accountId', s.id, 'mode', 'BUSINESS_MODE_' || upper(s.mode),
            'state', 'BUSINESS_ACCOUNT_STATE_' || upper(s.state),
            'users', coalesce(c.users, 0), 'waitingOrders', 0) ORDER BY s.id)
        FROM shown s LEFT JOIN counted c ON c.account_id = s.id), '[]'::jsonb),
    'nextPageToken', CASE WHEN (SELECT count(*) FROM page) > 100
        THEN (SELECT max(id) FROM shown) END,
    'asOf', to_char(transaction_timestamp() AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"')))::text
LIMIT 1
