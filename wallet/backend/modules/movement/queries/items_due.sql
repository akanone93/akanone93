-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- The next items of each open container, so that a large one does not hold up the others.
SELECT o.container_id, i.n, o.source, i.movement_type, i.destination
FROM (SELECT x.container_id, x.source FROM movement.container_order AS x
    WHERE x.closed_ms IS NULL AND x.container_id > $1
    ORDER BY x.container_id LIMIT $2) AS o
CROSS JOIN LATERAL (SELECT w.n, p.movement_type, p.destination
    FROM movement.container_item AS w
    JOIN movement.item_plan AS p ON p.container_id = w.container_id AND p.n = w.n
    WHERE w.container_id = o.container_id AND w.state = 'waiting'
    ORDER BY w.n LIMIT $3) AS i
ORDER BY i.n, o.container_id
LIMIT $2 * $3
