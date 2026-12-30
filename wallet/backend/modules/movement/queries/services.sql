-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT m.id, s.module, s.lifetime_ms, coalesce((SELECT sum(r.amount) FROM movement.report AS r
    JOIN movement.booked AS b ON b.movement_id = r.movement_id AND b.seq = r.seq
    WHERE r.movement_id = m.id AND NOT r.released), 0)::bigint
FROM movement.movement AS m
JOIN movement.service AS s ON s.quote_id = m.quote_id
WHERE m.id = ANY ($1)
LIMIT cardinality($1)
