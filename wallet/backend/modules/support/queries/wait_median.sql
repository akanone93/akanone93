-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT percentile_disc(0.5) WITHIN GROUP (ORDER BY x.seconds)
FROM (SELECT extract(epoch FROM c.first_answered_at - c.created_at)::bigint AS seconds
    FROM support.conversation AS c
    WHERE c.team = $1 AND c.first_answered_at IS NOT NULL
    ORDER BY c.first_answered_at DESC LIMIT $2) AS x
