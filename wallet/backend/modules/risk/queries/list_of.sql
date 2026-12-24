-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT version, published_at FROM risk.list_state WHERE list = $1 LIMIT 1
