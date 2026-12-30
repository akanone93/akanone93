-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- The newest year whose last day is filled, if no day since the first one is missing.
SELECT extract(year FROM y.last)::integer, greatest(y.first, date_trunc('year', y.last))::date::text
FROM (
    SELECT min(f.day) AS first, (SELECT max(e.day) FROM report.filled AS e
        WHERE e.data_set = 'customer_charges' AND extract(month FROM e.day) = 12
            AND extract(day FROM e.day) = 31) AS last
    FROM report.filled AS f WHERE f.data_set = 'customer_charges'
) AS y
WHERE (SELECT count(*) FROM report.filled AS f WHERE f.data_set = 'customer_charges'
        AND f.day BETWEEN greatest(y.first, date_trunc('year', y.last)::date) AND y.last)
    = y.last - greatest(y.first, date_trunc('year', y.last)::date) + 1
LIMIT 1
