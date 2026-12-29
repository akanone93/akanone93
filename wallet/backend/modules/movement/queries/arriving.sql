-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT m.id, m.created_ms, i.connector, i.network_ref, i.receiver_hash
FROM movement.movement AS m
JOIN movement.incoming AS i ON i.movement_id = m.id
WHERE m.state = 'checking' AND m.channel = 'network'
    AND m.created_ms <= $1 AND (m.created_ms, m.id) > ($3, $4)
ORDER BY m.created_ms, m.id LIMIT $2
