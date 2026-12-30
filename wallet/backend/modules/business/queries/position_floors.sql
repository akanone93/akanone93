-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT f.account_id, f.amount, f.currency, a.wallet_ids
FROM business.floor f JOIN business.account a ON a.id = f.account_id AND a.state = 'active'
WHERE f.amount IS NOT NULL AND ($1::text IS NULL OR f.account_id = $1)
LIMIT 1000
