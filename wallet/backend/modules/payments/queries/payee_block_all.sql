-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE payment.debit_payee SET state = 'blocked'
WHERE party_id = $1 AND state <> 'blocked'
