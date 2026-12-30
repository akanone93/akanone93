-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT b.currency, b.booked, b.available, (extract(epoch FROM b.as_of) * 1000)::bigint
FROM wallet.last_balance AS b WHERE b.wallet_id = $1
LIMIT 1
