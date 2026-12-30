-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT m.id, m.created_ms
FROM movement.movement AS m
WHERE m.state NOT IN ('completed', 'refused', 'failed', 'cancelled', 'expired')
    AND (m.party = $2 OR m.destination_party = $2)
    AND (m.created_ms, m.id) > ($3, $4)
ORDER BY m.created_ms, m.id LIMIT $1
