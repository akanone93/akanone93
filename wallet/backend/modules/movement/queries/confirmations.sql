-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT c.party, c.approval_id, c.content_hash FROM (
    SELECT 0 AS place, m.party, m.approval_id, m.approval_hash AS content_hash
    FROM movement.movement AS m WHERE m.id = $1
    UNION ALL
    SELECT 1, a.party, a.approval_id, a.content_hash
    FROM movement.approval AS a WHERE a.movement_id = $1 AND a.decision = 'approve'
) AS c ORDER BY c.place, c.party
LIMIT 100
