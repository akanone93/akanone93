-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE market.version SET
    rollout_share = rollout_steps[array_position(rollout_steps, rollout_share) + 1],
    step_since = date_trunc('milliseconds', transaction_timestamp())
WHERE mini_app_id = $1 AND number = $2 AND state = 'rolling_out' AND rollout_share < 1000000
