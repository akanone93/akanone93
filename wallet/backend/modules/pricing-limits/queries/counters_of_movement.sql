-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT counter_id FROM pricing.entries WHERE movement_id = $1 ORDER BY counter_id LIMIT 1000
