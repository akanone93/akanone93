-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT x.day, x.target, x.state, x.sum, x.receipt FROM (
    SELECT g.business_date::text AS day, 'general_ledger' AS target, g.state AS state,
        encode(coalesce(g.control_sum, g.source_sum), 'hex') AS sum,
        CASE WHEN g.state = 'delivered' THEN g.receipt_ref END AS receipt
    FROM report.gl_delivery g
    WHERE $1::text IS NULL OR g.business_date <= $1::text::date
    UNION ALL
    SELECT w.day::text, 'warehouse',
        CASE WHEN bool_and(w.state = 'delivered') THEN 'delivered' ELSE 'queued' END,
        encode(sha256(string_agg(w.sha256, ''::bytea
            ORDER BY w.data_set COLLATE "C", w.schema_version)), 'hex'),
        NULL
    FROM report.warehouse_batch w
    WHERE $1::text IS NULL OR w.day <= $1::text::date
    GROUP BY w.day
) x
WHERE $1::text IS NULL OR (x.day, x.target) < ($1::text, $2::text)
ORDER BY x.day DESC, x.target DESC
LIMIT $3
