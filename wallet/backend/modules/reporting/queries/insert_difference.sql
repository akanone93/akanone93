-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO report.run_difference (run_id, line_key, change, before_amount, after_amount,
    before_records, after_records)
SELECT $1, coalesce(a.line_key, b.line_key),
    CASE WHEN b.line_key IS NULL THEN 'added' WHEN a.line_key IS NULL THEN 'removed'
        ELSE 'changed' END,
    b.amount, a.amount, b.records, a.records
FROM (SELECT line_key, amount, records FROM report.run_line WHERE run_id = $1) AS a
FULL JOIN (SELECT line_key, amount, records FROM report.run_line WHERE run_id = $2) AS b
    ON a.line_key = b.line_key
WHERE a.line_key IS NULL OR b.line_key IS NULL
    OR (a.amount, a.records) IS DISTINCT FROM (b.amount, b.records)
