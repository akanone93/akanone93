-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH mine AS (
    SELECT c.movement FROM risk.completed AS c
    WHERE (c.source = $3 OR c.destination = $3)
        AND ($7 = 'hourly' AND c.hourly_at = $5 OR $7 = 'daily' AND c.daily_at = $5)
)
INSERT INTO risk.alert (id, rule_id, subject, period_start, period_end, movements,
    movement_count, case_id)
SELECT $1, $2, $3, $4, $5,
    ARRAY(SELECT movement FROM mine ORDER BY movement LIMIT 500),
    (SELECT count(*) FROM mine), $6
ON CONFLICT (rule_id, subject, period_start, period_end) DO UPDATE
    SET movements = excluded.movements, movement_count = excluded.movement_count
RETURNING (id = $1)
