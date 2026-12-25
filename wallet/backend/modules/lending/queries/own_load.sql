-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT LEAST(coalesce(sum(l.monthly_load), 0), 9223372036854775807)::bigint
FROM lending.loan AS l
WHERE l.borrower = $1 AND l.currency = $2 AND l.state NOT IN ('repaid', 'cancelled')
LIMIT 1
