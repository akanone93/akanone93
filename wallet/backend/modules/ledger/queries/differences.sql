-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT d.check_code, d.block_no, d.account_id, d.currency, d.expected, d.found
FROM ledger.proof_difference AS d WHERE d.proof_number = $1 ORDER BY d.place LIMIT 10000
