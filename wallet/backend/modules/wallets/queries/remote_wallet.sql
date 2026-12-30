-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT r.wallet_ref FROM wallet.remote_wallet AS r WHERE r.wallet_id = $1
LIMIT 1
