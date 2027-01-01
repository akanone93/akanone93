-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT EXISTS (
    SELECT 1 FROM movement.movement AS e
    WHERE e.source = m.source AND e.destination = m.destination
        AND e.state = 'completed' AND e.created_ms < m.created_ms
), movement.money_missing(m.id)
FROM movement.movement AS m WHERE m.id = $1
LIMIT 1
