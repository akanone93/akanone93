-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT id, account_id FROM wallet.wallet WHERE account_id = ANY ($1)
LIMIT 1000
