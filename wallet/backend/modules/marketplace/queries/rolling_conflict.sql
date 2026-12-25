-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT count(*) > 1 FROM market.version AS v WHERE v.mini_app_id = $1 AND v.rollout_share < 1000000
    AND (v.state = 'rolling_out'
        OR (v.state = 'stopped' AND (v.number = $2 OR ($2 = 0 AND v.stopped_with_app))))
LIMIT 1
