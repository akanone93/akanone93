-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH today AS (SELECT date_trunc('day', clock_timestamp(), 'UTC') AS start)
SELECT t.start + make_interval(hours => extract(hour FROM f.at AT TIME ZONE 'UTC')::integer),
    (sum(f.net_minor) / greatest($2::bigint / 7, 1))::bigint
FROM agents.float_flow AS f CROSS JOIN today AS t
WHERE f.outlet_id = $1 AND f.at >= t.start - $2::bigint * interval '1 day' AND f.at < t.start
    AND extract(isodow FROM f.at AT TIME ZONE 'UTC') = extract(isodow FROM t.start AT TIME ZONE 'UTC')
    AND extract(hour FROM f.at AT TIME ZONE 'UTC') >= extract(hour FROM clock_timestamp() AT TIME ZONE 'UTC')
GROUP BY 1 ORDER BY 1
LIMIT 1000
