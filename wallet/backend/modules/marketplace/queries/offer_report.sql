-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT jsonb_build_object('offer', jsonb_build_object('offerId', o.id,
    'state', 'MARKET_OFFER_STATE_' || upper(market.offer_now(o.state, o.starts_at, o.ends_at,
        o.partner_id)),
    'budget', jsonb_build_object('currencyCode', o.currency, 'minorUnits', o.budget::text),
    'used', jsonb_build_object('currencyCode', o.currency, 'minorUnits', o.used::text),
    'reserved', jsonb_build_object('currencyCode', o.currency, 'minorUnits', o.reserved::text),
    'uses', ((SELECT count(*) FROM market.benefit AS b WHERE b.offer_id = o.id
            AND b.shop_id IS NULL AND b.state NOT IN ('cancelled', 'refused'))
        + (SELECT count(*) FROM market.coupon_use AS u
            WHERE u.offer_id = o.id AND u.state <> 'freed'))::text),
    'reach', (SELECT count(*) FROM (
        SELECT b.party_id FROM market.benefit AS b WHERE b.offer_id = o.id
        UNION SELECT u.party_id FROM market.coupon_use AS u WHERE u.offer_id = o.id
        UNION SELECT c.party_id FROM market.coupon AS c
            WHERE c.offer_id = o.id AND c.party_id IS NOT NULL
        UNION SELECT n.party_id FROM market.offer_notice AS n WHERE n.offer_id = o.id) AS p)::text,
    'refunds', jsonb_build_object('currencyCode', o.currency, 'minorUnits',
        (SELECT coalesce(sum(b.original - b.value), 0) FROM market.benefit AS b
            WHERE b.offer_id = o.id)::text))::text
FROM market.offer AS o WHERE o.id = $1
LIMIT 1
