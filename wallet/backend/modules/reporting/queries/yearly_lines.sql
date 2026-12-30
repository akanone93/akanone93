-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- The sums of the next customers that have no statement of the year yet.
SELECT f.party_id, f.category, f.currency, sum(f.amount)::bigint
FROM report.fact AS f
WHERE f.data_set = 'customer_charges' AND f.live AND f.currency IS NOT NULL
    AND f.business_date BETWEEN make_date($1, 1, 1) AND make_date($1, 12, 31)
    AND f.party_id IN (
        SELECT DISTINCT n.party_id FROM report.fact AS n
        WHERE n.data_set = 'customer_charges' AND n.live AND n.party_id IS NOT NULL
            AND n.business_date BETWEEN make_date($1, 1, 1) AND make_date($1, 12, 31)
            AND NOT EXISTS (SELECT FROM report.yearly_statement AS y
                WHERE y.year = $1 AND y.party_id = n.party_id)
        ORDER BY n.party_id LIMIT 100)
GROUP BY f.party_id, f.category, f.currency
ORDER BY f.party_id, f.category, f.currency
LIMIT 10001
