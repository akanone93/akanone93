-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.day::text, c.category, c.currency, sum(c.amount)::bigint
FROM insight.counted($1, $2::text::date, $3::text::date) AS c
WHERE c.direction = 'out'
GROUP BY c.day, c.category, c.currency ORDER BY c.day LIMIT 100000
