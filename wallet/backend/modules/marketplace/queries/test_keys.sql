-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT jsonb_strip_nulls(jsonb_build_object('fingerprint', k.fingerprint,
    'environment', 'MARKET_KEY_ENVIRONMENT_TEST',
    'addedAt', to_char(k.added_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
    'lastUsedAt', to_char(k.last_used_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
    'endedAt', to_char(k.ended_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"')))::text
FROM market.partner_key AS k WHERE k.partner_id = $1 AND k.environment = 'test'
ORDER BY k.added_at, k.fingerprint LIMIT 100
