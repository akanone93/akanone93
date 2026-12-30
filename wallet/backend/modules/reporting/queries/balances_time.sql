-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT (extract(epoch FROM as_of) * 1000)::bigint FROM report.filled
WHERE data_set = 'ledger_balances'
ORDER BY day DESC
LIMIT 1
