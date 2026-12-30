-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT mini_app_id, number, rollout_share
    FROM market.due_steps($1)
)
SELECT d.mini_app_id, d.number, d.rollout_share
FROM done AS d
