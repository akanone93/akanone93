-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.state FROM payment.debit_payee p WHERE p.party_id = $1 AND p.payee_hash = $2 LIMIT 1
