-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT m.id, m.created_ms FROM movement.movement AS m
WHERE (m.state = 'received' OR (m.state = 'awaiting_approval' AND movement.agreed(m.id)))
    -- Money received is carried on by the next report of the network.
    AND m.channel <> 'network'
    AND m.created_ms <= $1 AND (m.created_ms, m.id) > ($3, $4)
ORDER BY m.created_ms, m.id LIMIT $2
