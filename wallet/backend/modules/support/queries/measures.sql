-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT
    coalesce(percentile_disc(0.5) WITHIN GROUP (
        ORDER BY extract(epoch FROM c.first_answered_at - c.created_at)::bigint), 0),
    coalesce(percentile_disc(0.5) WITHIN GROUP (
        ORDER BY extract(epoch FROM c.solved_at - c.created_at)::bigint), 0),
    coalesce(count(c.reopened_at) * 1000000 / nullif(count(c.solved_at), 0), 0)
FROM support.conversation AS c
WHERE c.created_at >= ($1::text)::date::timestamp AT TIME ZONE 'UTC'
    AND c.created_at < (($2::text)::date + 1)::timestamp AT TIME ZONE 'UTC'
LIMIT 1
