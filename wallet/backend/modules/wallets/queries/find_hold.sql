-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT wallet_id FROM wallet.hold WHERE hold_id = $1
LIMIT 1
