-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT d.amount, d.state FROM lending.batch_debit AS d
WHERE d.loan_id = $1 AND d.batch_id = $2 LIMIT 1
