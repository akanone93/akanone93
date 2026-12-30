-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT a.total::text, a.lines::text FROM lending.allowance AS a
WHERE a.currency = $1 AND a.state IN ('open', 'booked')
ORDER BY a.business_date DESC LIMIT 1
