-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.shop_id FROM market.partner AS p WHERE p.id = $1
LIMIT 1
