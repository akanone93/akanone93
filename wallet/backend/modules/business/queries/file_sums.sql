-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT coalesce(jsonb_agg(jsonb_build_object('state',
    'BUSINESS_LINE_STATE_' || upper(s.state), 'count', s.n, 'sum', jsonb_build_object(
        'currencyCode', s.currency, 'minorUnits', s.total::text)) ORDER BY s.state), '[]')::text AS outcome
FROM (SELECT l.state, f.currency, count(*) AS n, coalesce(sum(l.amount_minor), 0) AS total
    FROM business.file_line l JOIN business.file f ON f.id = l.file_id
    WHERE l.file_id = $1 AND NOT l.left_out AND f.currency IS NOT NULL
    GROUP BY l.state, f.currency) AS s)
SELECT d.outcome FROM done AS d
