-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT DISTINCT ON (c.movement_id) c.movement_id, s.connector, c.carried_out, c.proof,
    m.currency, m.received, c.at_ms
FROM movement.contradiction AS c
JOIN movement.sent AS s ON s.movement_id = c.movement_id
JOIN movement.movement AS m ON m.id = c.movement_id
WHERE c.movement_id > $1
    AND NOT EXISTS (SELECT FROM movement.exception AS e WHERE e.movement_id = c.movement_id)
ORDER BY c.movement_id, c.at_ms, c.proof LIMIT $2
