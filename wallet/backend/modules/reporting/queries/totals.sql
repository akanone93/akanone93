-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Totals per category and currency; a currency is never added to another (RPT-014). A sum
-- that leaves the range of a minor unit fails, it is not cut.
SELECT category, currency, sum(amount)::bigint, count(*)
FROM report.fact
WHERE data_set = $1 AND business_date BETWEEN $2::text::date AND $3::text::date AND live
GROUP BY category, currency
ORDER BY category, currency
LIMIT 1001
