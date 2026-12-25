-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT DISTINCT c.category
FROM market.version AS v
JOIN market.mini_app AS a ON a.id = v.mini_app_id AND cardinality(a.stoppers) = 0
JOIN market.partner AS p ON p.id = a.partner_id AND p.state = 'active'
CROSS JOIN unnest(v.categories) AS c (category)
WHERE v.state = 'live' AND ($1::bigint IS NULL OR v.age_limit <= $1)
ORDER BY c.category LIMIT 200
