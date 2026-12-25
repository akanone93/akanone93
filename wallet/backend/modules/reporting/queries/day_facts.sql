-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT data_set, record_key, party_id, category, currency, amount
FROM report.fact
WHERE business_date = $1::text::date AND live AND data_set <> 'tax_residence'
    AND (data_set, record_key) > ($2::text, $3::text)
ORDER BY data_set, record_key
LIMIT 1000
