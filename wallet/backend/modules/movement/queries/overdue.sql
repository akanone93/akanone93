-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT m.id FROM movement.movement AS m
JOIN movement.quote AS q ON q.id = m.quote_id
LEFT JOIN movement.need AS n ON n.quote_id = m.quote_id
WHERE m.state = 'awaiting_approval' AND m.movement_type <> 'claim_transfer' AND q.expires_ms <= $1
    AND (cardinality(n.holders) > 0
        OR NOT EXISTS (SELECT FROM movement.approval AS a WHERE a.movement_id = m.id))
ORDER BY m.created_ms, m.id LIMIT $2
