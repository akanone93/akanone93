-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT jsonb_build_object('keys', coalesce(jsonb_agg(jsonb_strip_nulls(jsonb_build_object(
    'fingerprint', k.fingerprint,
    'environment', 'MARKET_KEY_ENVIRONMENT_' || upper(k.environment),
    'addedAt', to_char(k.added_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
    'lastUsedAt', to_char(k.last_used_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
    'endedAt', to_char(k.ended_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"')))
    ORDER BY k.added_at, k.fingerprint), '[]'::jsonb))::text
FROM (SELECT x.fingerprint, x.environment, x.added_at, x.last_used_at, x.ended_at
    FROM market.partner_key AS x WHERE x.partner_id = $1 AND x.environment = $2
    ORDER BY x.added_at DESC LIMIT 100) AS k
