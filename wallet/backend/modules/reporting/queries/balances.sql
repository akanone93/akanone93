-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT f.category, f.currency, sum(f.amount)::bigint
FROM report.fact f
WHERE f.data_set = 'ledger_balances' AND f.live AND f.currency IS NOT NULL
    AND f.business_date = (SELECT max(d.day) FROM report.filled d
        WHERE d.data_set = 'ledger_balances')
GROUP BY f.currency, f.category
ORDER BY f.currency, f.category
LIMIT 1000
