-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE market.version SET state = 'rolling_out', rollout_steps = $3,
    rollout_share = ($3::integer[])[1], step_seconds = ($4::bigint)::integer,
    step_since = date_trunc('milliseconds', transaction_timestamp())
WHERE mini_app_id = $1 AND number = $2 AND state = 'approved'
