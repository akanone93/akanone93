-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT i.n, CASE i.state WHEN 'taken' THEN m.state WHEN 'waiting' THEN 'received'
    ELSE i.state END, r.movement_id, coalesce(i.reason, m.reason)
FROM movement.container_item AS i
LEFT JOIN movement.item_run AS r ON r.container_id = i.container_id AND r.n = i.n
LEFT JOIN movement.movement AS m ON m.id = r.movement_id
WHERE i.container_id = $1 AND i.n > $2
ORDER BY i.n
LIMIT $3
