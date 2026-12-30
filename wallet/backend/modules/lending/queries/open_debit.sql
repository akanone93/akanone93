-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT d.business_date::text, d.slot, d.amount, d.floor FROM lending.debit AS d
WHERE d.loan_id = $1 AND d.state = 'sent' LIMIT 1
