-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT r.id, r.side FROM wallet.restriction AS r
WHERE r.wallet_id = $1 AND r.source = 'provider' AND r.state = 'active'
LIMIT 10
