-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT EXISTS (SELECT 1 FROM market.version AS v WHERE v.mini_app_id = $1
    AND v.state = 'rolling_out' AND v.rollout_share < 1000000)
LIMIT 1
