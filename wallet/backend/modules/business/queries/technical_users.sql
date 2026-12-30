-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH page AS (SELECT t.id, t.key_fingerprint, t.rights, t.state, t.last_used_at
    FROM business.technical_user t
    WHERE t.account_id = $1 AND t.id::text > coalesce($2, '') ORDER BY t.id::text LIMIT 100)
SELECT jsonb_strip_nulls(jsonb_build_object('technicalUsers', coalesce((SELECT jsonb_agg(
        jsonb_build_object('technicalUserId', p.id, 'keyFingerprint', p.key_fingerprint,
            'rights', p.rights, 'state', 'BUSINESS_TECHNICAL_STATE_' || upper(p.state),
            'lastUsedAt', to_char(p.last_used_at AT TIME ZONE 'UTC',
                'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"')) ORDER BY p.id::text) FROM page p), '[]'),
    'nextPageToken', CASE WHEN (SELECT count(*) FROM page) = 100
        THEN (SELECT max(p.id::text) FROM page p) END,
    'asOf', to_char(transaction_timestamp() AT TIME ZONE 'UTC',
        'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"')))::text LIMIT 1
