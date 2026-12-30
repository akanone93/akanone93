-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT v.currency, v.class, sum(v.base)::bigint
FROM (SELECT l.currency, coalesce(l.arrears_class, 'current') AS class,
        l.outstanding + l.interest_due AS base
    FROM lending.loan AS l WHERE l.state IN ('active', 'overdue', 'restructured')
    UNION ALL SELECT DISTINCT a.currency, 'current', 0::bigint FROM lending.allowance AS a) AS v
GROUP BY v.currency, v.class ORDER BY v.currency, v.class LIMIT 1000
