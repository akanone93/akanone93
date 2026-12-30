-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT w.id, w.movement_id, w.party_id, w.due_at, w.level::smallint
FROM (SELECT c.id, c.movement_id, c.party_id, c.due_at, c.warned,
        CASE WHEN c.granted IS NOT NULL THEN 5
            WHEN transaction_timestamp() >= c.due_at THEN 4
            WHEN transaction_timestamp() >= c.opened_at + (c.due_at - c.opened_at) * 0.8 THEN 3
            WHEN transaction_timestamp() >= c.opened_at + (c.due_at - c.opened_at) * 0.5 THEN 2
            ELSE 1 END AS level
    FROM support.incoming_claim AS c WHERE c.warned < 5) AS w
WHERE w.level > w.warned
ORDER BY w.due_at, w.id LIMIT 100
