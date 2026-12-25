-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE lending.debit AS d SET state = $4
WHERE d.loan_id = $1 AND d.business_date = $2::text::date AND d.slot = $3 AND d.state = 'sent'
