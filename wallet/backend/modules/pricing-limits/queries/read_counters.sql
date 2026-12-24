-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.id,
    CASE WHEN c.measure = 'receivers' THEN pricing.receivers(c.id, w.from_at)
        WHEN c.window_ms IS NULL THEN c.used
        ELSE c.used - pricing.gone(c.id, c.counted_from, w.from_at) END,
    c.reserved,
    (SELECT pricing.ms(min(e.at)) FROM pricing.entries AS e
        JOIN pricing.reservations AS r ON r.movement_id = e.movement_id
        WHERE c.window_ms IS NOT NULL AND e.counter_id = c.id AND e.at > w.from_at
            AND (r.state IN ('reserved', 'confirmed') OR (r.state = 'returned' AND NOT e.frees))),
    k.receiver IS NOT NULL AND EXISTS (
        SELECT FROM pricing.entries AS e
        JOIN pricing.reservations AS r ON r.movement_id = e.movement_id
        WHERE e.counter_id = c.id AND e.receiver = k.receiver
            AND (r.state = 'reserved' OR (e.at > w.from_at
                AND (r.state = 'confirmed' OR (r.state = 'returned' AND NOT e.frees)))))
FROM unnest($1::uuid[], $2::text[]) AS k (id, receiver)
JOIN pricing.counters AS c ON c.id = k.id
CROSS JOIN LATERAL (SELECT CASE WHEN c.window_ms IS NULL THEN c.counted_from
    ELSE greatest(c.counted_from, pricing.at($3) - c.window_ms * interval '1 millisecond')
    END AS from_at) AS w
LIMIT 1000
