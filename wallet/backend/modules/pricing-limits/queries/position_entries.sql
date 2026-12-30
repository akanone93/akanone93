-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT currency, units FROM pricing.position_entries WHERE movement_id = $1
ORDER BY currency
LIMIT 1000
