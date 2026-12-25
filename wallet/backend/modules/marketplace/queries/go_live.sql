-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE market.version SET state = 'live'
WHERE mini_app_id = $1 AND number = $2 AND state = 'rolling_out' AND rollout_share = 1000000
