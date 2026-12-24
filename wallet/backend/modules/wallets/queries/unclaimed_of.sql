-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT u.wallet_id, u.receiver FROM wallet.unclaimed AS u WHERE u.id = $1 LIMIT 1
