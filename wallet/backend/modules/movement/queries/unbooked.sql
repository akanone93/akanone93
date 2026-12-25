-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT r.seq, r.released, r.amount, r.closing, coalesce((SELECT sum(x.amount)
    FROM movement.report AS x WHERE x.movement_id = r.movement_id AND x.seq < r.seq), 0)::bigint
FROM movement.report AS r
WHERE r.movement_id = $1 AND NOT EXISTS (SELECT FROM movement.booked AS b
    WHERE b.movement_id = r.movement_id AND b.seq = r.seq)
ORDER BY r.seq LIMIT 1
