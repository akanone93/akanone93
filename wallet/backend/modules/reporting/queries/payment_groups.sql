-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT f.currency, f.category, count(*), sum(f.amount)::bigint, count(DISTINCT f.party_id)
FROM report.fact f
WHERE f.data_set = 'movements' AND f.live AND f.currency IS NOT NULL
    AND f.business_date > $1::text::date - 30 AND f.business_date <= $1::text::date
    AND f.category NOT IN ('own_transfer', 'probe')
GROUP BY f.currency, f.category
ORDER BY f.currency, f.category
LIMIT 1000
