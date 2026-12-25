-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT to_char(date_trunc('month', c.day::timestamp), 'YYYY-MM-DD'), c.currency,
    c.direction, c.category, c.receiver_key, sum(c.amount)::bigint
FROM insight.counted($1, $2::text::date, $3::text::date) AS c
GROUP BY 1, 2, 3, 4, 5 ORDER BY 1, 2, 3, 4, 5 LIMIT 100000
