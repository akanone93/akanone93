-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT count(*) FROM lending.debit AS d WHERE d.loan_id = $1 AND d.business_date = $2::text::date
LIMIT 1
