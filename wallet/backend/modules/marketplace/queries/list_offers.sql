-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT o.id, jsonb_strip_nulls(jsonb_build_object('offerId', o.id, 'partnerId', o.partner_id,
    'termsRef', o.terms_ref,
    'from', to_char(o.starts_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
    'to', to_char(o.ends_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
    'state', 'MARKET_OFFER_STATE_RUNNING'))::text
FROM market.offer AS o
WHERE o.state = 'open' AND o.ends_at > transaction_timestamp()
    AND market.offer_now(o.state, o.starts_at, o.ends_at, o.partner_id) = 'running'
    AND (o.level IS NULL OR o.level = $2)
    AND (o.segment IS NULL OR o.segment = ANY ($3))
    AND o.tags <@ $4
    AND o.used + o.reserved < o.budget
    AND (SELECT count(*) FROM market.benefit AS b WHERE b.offer_id = o.id AND b.party_id = $1
        AND b.state NOT IN ('cancelled', 'refused')) < o.person_count
    AND (SELECT count(*) FROM market.coupon_use AS u WHERE u.offer_id = o.id
        AND u.party_id = $1 AND u.state <> 'freed') < o.person_count
    AND ($5::text IS NULL OR o.id > $5)
ORDER BY o.id LIMIT $6
