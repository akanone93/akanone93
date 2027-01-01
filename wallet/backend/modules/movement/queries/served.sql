-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT m.id, m.created_ms FROM movement.movement AS m
WHERE m.state = 'authorised' AND m.movement_type IN ('partner_payment', 'card_withdrawal')
    AND (m.created_ms, m.id) > ($3, $4)
    AND (EXISTS (SELECT FROM movement.deadline AS d
            WHERE d.movement_id = m.id AND d.deadline_ms <= $1)
        OR EXISTS (SELECT FROM movement.report AS r WHERE r.movement_id = m.id
            AND NOT EXISTS (SELECT FROM movement.booked AS b
                WHERE b.movement_id = r.movement_id AND b.seq = r.seq)))
ORDER BY m.created_ms, m.id LIMIT $2
