-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT (to_jsonb(g) || jsonb_build_object(
    'created', to_char(g.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
    'exit_requested',
    to_char(g.exit_requested_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
    'exit_allowed',
    to_char(g.exit_allowed_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
    'exit_open', coalesce(g.exit_allowed_at <= clock_timestamp(), false)))::text
FROM savings.goal AS g
WHERE (g.owner_party = $1 OR g.controller_party = $1) AND g.pot_wallet IS NOT NULL
    AND ($2::uuid IS NULL OR g.id > $2)
ORDER BY g.id
LIMIT $3
