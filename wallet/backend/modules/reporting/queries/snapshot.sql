-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- The lines of a run, taken in one statement. A field that the report does not show is not
-- copied.
INSERT INTO report.run_line (run_id, n, line_key, business_date, category, currency, amount,
    records, party_id, detail)
SELECT $1, row_number() OVER (ORDER BY g.d, g.c COLLATE "C", g.cur COLLATE "C",
        g.p COLLATE "C", g.det COLLATE "C", g.k COLLATE "C"),
    concat(g.k, '|', to_char(g.d, 'YYYY-MM-DD'), '|', g.c, '|', g.cur, '|', g.p, '|', g.det),
    g.d, g.c, g.cur, g.amount, g.records, g.p, g.det
FROM (
    SELECT CASE WHEN $5 THEN f.record_key END AS k,
        CASE WHEN $6 THEN f.business_date END AS d,
        CASE WHEN $7 THEN f.category END AS c,
        f.currency AS cur, sum(f.amount)::bigint AS amount, count(*) AS records,
        CASE WHEN $8 THEN f.party_id END AS p,
        CASE WHEN $9 THEN f.detail END AS det
    FROM report.fact f
    WHERE f.data_set = $2 AND f.business_date BETWEEN $3::text::date AND $4::text::date
        AND f.live AND ($10::text IS NULL OR f.category = $10)
        AND ($11::text IS NULL OR f.party_id = $11)
    GROUP BY 1, 2, 3, 4, 7, 8
) AS g
