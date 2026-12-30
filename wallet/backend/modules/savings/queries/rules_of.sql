-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT (to_jsonb(r) || jsonb_build_object('currency', g.currency))::text
FROM savings.rule AS r JOIN savings.goal AS g ON g.id = r.goal_id
WHERE r.goal_id = $1 AND r.state <> 'ended'
ORDER BY r.id
LIMIT 100
