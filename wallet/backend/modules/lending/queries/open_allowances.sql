-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT a.business_date::text, a.currency, a.change FROM lending.allowance AS a
WHERE a.state = 'open' ORDER BY a.business_date, a.currency LIMIT $1
