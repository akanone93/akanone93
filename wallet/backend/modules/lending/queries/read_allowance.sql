-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT DISTINCT ON (a.currency) a.currency, a.lines::text FROM lending.allowance AS a
WHERE $1 = '' OR a.business_date = nullif($1, '')::date
ORDER BY a.currency, a.business_date DESC LIMIT 1000
