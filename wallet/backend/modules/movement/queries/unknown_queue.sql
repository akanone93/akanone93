-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT m.id, a.at_ms, m.created_ms
FROM movement.movement AS m
JOIN movement.alert AS a ON a.movement_id = m.id AND a.kind = 'unknown'
WHERE m.state IN ('authorised', 'dispatched', 'pending')
    AND m.state <> 'authorised' AND (m.created_ms, m.id) > ($2, $3)
ORDER BY m.created_ms, m.id LIMIT $1
