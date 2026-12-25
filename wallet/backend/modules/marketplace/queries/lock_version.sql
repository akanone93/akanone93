-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT state, revision, artifact, rollout_share
    FROM market.lock_version($1, $2)
)
SELECT d.state, d.revision, d.artifact, d.rollout_share
FROM done AS d
