-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT key FROM wallet.carried WHERE operation = $1 AND module = $2 AND key = $3
LIMIT 1
