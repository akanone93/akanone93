-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Whether the days are one period of the kind; a range is at most 366 days.
SELECT coalesce(t.b >= t.a AND t.b - t.a < 366 AND CASE $3
    WHEN 'day' THEN t.b = t.a
    WHEN 'week' THEN t.a = date_trunc('week', t.a)::date AND t.b = t.a + 6
    WHEN 'month' THEN t.a = date_trunc('month', t.a)::date
        AND t.b = (date_trunc('month', t.a) + interval '1 month -1 day')::date
    WHEN 'quarter' THEN t.a = date_trunc('quarter', t.a)::date
        AND t.b = (date_trunc('quarter', t.a) + interval '3 month -1 day')::date
    WHEN 'year' THEN t.a = date_trunc('year', t.a)::date
        AND t.b = (date_trunc('year', t.a) + interval '1 year -1 day')::date
    WHEN 'range' THEN true
    ELSE false END, false)
FROM (SELECT $1::text::date AS a, $2::text::date AS b) AS t
LIMIT 1
