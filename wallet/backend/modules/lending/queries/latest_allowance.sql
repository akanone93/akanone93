-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT a.business_date::text FROM lending.allowance AS a
WHERE a.currency = $1 ORDER BY a.business_date DESC LIMIT 1
