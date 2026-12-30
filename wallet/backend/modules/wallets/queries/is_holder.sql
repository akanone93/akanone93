-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT party_id FROM wallet.holder WHERE wallet_id = $1 AND party_id = $2 AND state = 'active'
LIMIT 1
