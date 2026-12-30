-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH days AS (
    SELECT (f.at AT TIME ZONE 'UTC')::date AS day, sum(f.net_minor)::bigint AS net
    FROM agents.float_flow AS f
    WHERE f.outlet_id = $1 AND f.at >= date_trunc('day', clock_timestamp(), 'UTC')
        - $2::bigint * interval '1 day'
        AND f.at < date_trunc('day', clock_timestamp(), 'UTC')
    GROUP BY 1)
SELECT coalesce(sum(greatest(-d.net, 0)), 0)::bigint,
    coalesce((SELECT ((clock_timestamp() AT TIME ZONE 'UTC')::date
        - (min(f.at) AT TIME ZONE 'UTC')::date) FROM agents.float_flow AS f
        WHERE f.outlet_id = $1), 0)::bigint
FROM days AS d
LIMIT 1
