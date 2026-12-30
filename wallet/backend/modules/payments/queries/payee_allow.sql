-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE payment.debit_payee SET state = 'allowed', approval_id = $3
WHERE party_id = $1 AND mandate_id = $2 AND state = 'asked'
