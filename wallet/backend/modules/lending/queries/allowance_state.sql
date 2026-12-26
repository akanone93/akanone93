-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT a.state FROM lending.allowance AS a
WHERE a.business_date = $1::text::date AND a.currency = $2 AND a.change = $3 AND a.released_by = $4 LIMIT 1
