-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT category, currency, sum(amount)::bigint, sum(records)::bigint
FROM report.run_line
WHERE run_id = $1
GROUP BY category, currency
ORDER BY category, currency
LIMIT 1001
