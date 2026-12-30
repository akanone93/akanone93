-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- An item that has begun is in the state of its movement (MOV-081).
SELECT s.state, count(*)::bigint, sum(s.amount)::bigint
FROM (SELECT CASE i.state WHEN 'taken' THEN m.state WHEN 'waiting' THEN 'received'
        ELSE i.state END AS state, i.amount
    FROM movement.container_item AS i
    LEFT JOIN movement.item_run AS r ON r.container_id = i.container_id AND r.n = i.n
    LEFT JOIN movement.movement AS m ON m.id = r.movement_id
    WHERE i.container_id = $1) AS s
GROUP BY s.state ORDER BY s.state
LIMIT 12
