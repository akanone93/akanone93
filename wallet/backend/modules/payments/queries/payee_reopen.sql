-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE payment.debit_payee SET state = 'asked', mandate_id = $3, approval_id = $4
WHERE party_id = $1 AND payee_hash = $2 AND state = 'blocked'
