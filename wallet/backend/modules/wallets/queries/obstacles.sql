-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT kind, hold_id FROM wallet.obstacles($1)
LIMIT 100
