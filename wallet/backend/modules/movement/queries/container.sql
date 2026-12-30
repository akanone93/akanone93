-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT o.party, o.movement_id, o.content_hash, m.state, c.count, c.currency, c.total
FROM movement.container_order AS o
JOIN movement.container AS c ON c.id = o.container_id
JOIN movement.movement AS m ON m.id = o.movement_id
WHERE o.container_id = $1
LIMIT 1
