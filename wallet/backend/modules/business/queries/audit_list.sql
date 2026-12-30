-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- An actor or subject that is not the ID of an entity is shown as the account itself.
WITH page AS (SELECT a.id, a.at, a.account_id, a.actor, a.action, a.subject, a.content_hash
    FROM business.audit a
    WHERE a.account_id = $1 AND ($2::text IS NULL OR NOT EXISTS (SELECT 1
        FROM business.audit k WHERE k.account_id = $1 AND k.id::text = $2)
        OR (a.at, a.id::text) < (
        SELECT b.at, b.id::text FROM business.audit b
        WHERE b.account_id = $1 AND b.id::text = $2))
    ORDER BY a.at DESC, a.id::text DESC LIMIT 101),
shown AS (SELECT id, at, account_id, actor, action, subject, content_hash FROM page
    ORDER BY at DESC, id::text DESC LIMIT 100)
SELECT jsonb_strip_nulls(jsonb_build_object('entries', coalesce((SELECT jsonb_agg(
        jsonb_build_object(
            'actor', CASE WHEN s.actor = 'system' THEN s.account_id ELSE s.actor END,
            'action', s.action,
            'subject', CASE WHEN s.subject ~ '^[a-z]{2,4}_[0-9a-hjkmnp-tv-z]{26}$'
                THEN s.subject ELSE s.account_id END,
            'at', business.utc(s.at), 'contentHash', s.content_hash)
        ORDER BY s.at DESC, s.id::text DESC) FROM shown s), '[]'::jsonb),
    'nextPageToken', CASE WHEN (SELECT count(*) FROM page) > 100
        THEN (SELECT s.id::text FROM shown s ORDER BY s.at, s.id::text LIMIT 1) END,
    'asOf', business.utc(transaction_timestamp())))::text
LIMIT 1
