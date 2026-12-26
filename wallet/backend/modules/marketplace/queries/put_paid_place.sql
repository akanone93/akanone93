-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT outcome, new_etag, new_starts, new_ends
    FROM market.put_paid_place($1, $2, $3::text::timestamptz, $4::text::timestamptz, $5, $6,
        $7, $8, $9)
)
SELECT d.outcome, d.new_etag,
    to_char(d.new_starts AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
    to_char(d.new_ends AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"')
FROM done AS d
