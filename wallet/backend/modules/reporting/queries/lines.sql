-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT n, to_char(business_date, 'YYYY-MM-DD'), category, currency, amount, records,
    party_id, detail
FROM report.run_line
WHERE run_id = $1 AND n > $2
ORDER BY n
LIMIT 1000
