-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH page AS (
    SELECT e.seq, e.kind, e.points, e.at FROM market.points_entry AS e
    WHERE e.party_id = $1 AND ($2::bigint IS NULL OR e.seq < $2)
    ORDER BY e.seq DESC LIMIT 100
)
SELECT jsonb_strip_nulls(jsonb_build_object(
    'open', (SELECT coalesce(sum(l.remaining), 0) FROM market.points_lot AS l
        WHERE l.party_id = $1 AND l.state = 'open'
            AND l.expires_at > transaction_timestamp())::text,
    'pending', (SELECT coalesce(sum(b.value - b.debt_taken), 0) FROM market.benefit AS b
        JOIN market.offer AS o ON o.id = b.offer_id
        WHERE b.party_id = $1 AND b.state IN ('pending', 'paying')
            AND o.benefit = 'points')::text,
    'debt', coalesce((SELECT a.debt FROM market.points_account AS a
        WHERE a.party_id = $1), 0)::text,
    'entries', coalesce((SELECT jsonb_agg(jsonb_build_object('kind', p.kind,
        'points', p.points::text,
        'at', to_char(p.at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"')) ORDER BY p.seq DESC) FROM page AS p),
        '[]'::jsonb),
    'nextPageToken', (SELECT CASE WHEN count(*) = 100 THEN min(p.seq)::text END
        FROM page AS p)))::text
