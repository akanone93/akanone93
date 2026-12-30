-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT n, data_set, record_key, party_id, business_date::text, category, currency, amount, entry
FROM report.extract_line
WHERE n > $1
ORDER BY n
LIMIT 1000
