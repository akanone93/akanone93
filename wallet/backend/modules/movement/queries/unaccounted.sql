-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT m.id, m.created_ms
FROM movement.movement AS m
WHERE m.state NOT IN ('completed', 'refused', 'failed', 'cancelled', 'expired')
    AND m.state <> 'held'
    AND NOT (m.state IN ('dispatched', 'pending') AND EXISTS (
        SELECT 1 FROM movement.alert AS a
        WHERE a.movement_id = m.id AND a.kind = 'unknown'))
    AND (m.created_ms, m.id) > ($2, $3) AND m.created_ms <= $4
ORDER BY m.created_ms, m.id LIMIT $1
