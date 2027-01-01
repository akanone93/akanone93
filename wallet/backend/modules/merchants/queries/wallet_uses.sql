-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- What is tied to a wallet (WAL-080): its kind, its ID and what frees the wallet.
SELECT 'merchant', m.id, 'merchant.Close' FROM merchants.merchant AS m
WHERE m.wallet_id = $1 AND m.state <> 'closed'
ORDER BY m.id LIMIT 100
