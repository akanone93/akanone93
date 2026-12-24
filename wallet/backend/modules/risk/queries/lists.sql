-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT list, version, published_at > transaction_timestamp() - $1::int * interval '1 second'
FROM risk.list_state ORDER BY list LIMIT 1000
