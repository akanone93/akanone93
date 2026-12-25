-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT (to_jsonb(r) || jsonb_build_object('currency', g.currency))::text
FROM savings.rule AS r JOIN savings.goal AS g ON g.id = r.goal_id
WHERE r.state = 'active' AND r.kind IN ('fixed_plan', 'month_end_surplus')
    AND ($1::uuid IS NULL OR r.id > $1)
ORDER BY r.id
LIMIT 500
