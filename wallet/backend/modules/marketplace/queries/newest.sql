-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT v.number, v.revision, v.state FROM market.version AS v
WHERE v.mini_app_id = $1 ORDER BY v.number DESC LIMIT 1
