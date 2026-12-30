-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO migration.figure (run_id, phase, name, value)
SELECT $1, $2, f.name, f.value FROM (
    SELECT l.object_type || n.suffix AS name, n.value
    FROM (SELECT g.object_type, count(*) AS read,
            count(*) FILTER (WHERE g.result IS DISTINCT FROM 'rejected') AS valid,
            count(*) FILTER (WHERE g.result = 'rejected') AS rejected
        FROM migration.line AS g JOIN migration.run AS u ON u.id = g.run_id AND u.generation = g.generation
        WHERE g.run_id = $1 GROUP BY g.object_type) AS l
    CROSS JOIN LATERAL (VALUES ('_read', l.read), ('_valid', l.valid), ('_rejected', l.rejected)) AS n (suffix, value)
    UNION ALL
    SELECT 'sum_' || lower(x.currency), x.amount
    FROM jsonb_to_recordset($3::text::jsonb) AS x (currency text, amount bigint)) AS f
ON CONFLICT (run_id, phase, name) DO UPDATE SET value = excluded.value
