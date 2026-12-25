-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT c.movement_id, c.until_ms FROM movement.claim AS c
JOIN movement.movement AS m ON m.id = c.movement_id
WHERE m.state = 'awaiting_approval' AND c.until_ms <= $1 AND (c.until_ms, c.movement_id) > ($3, $4)
ORDER BY c.until_ms, c.movement_id LIMIT $2
