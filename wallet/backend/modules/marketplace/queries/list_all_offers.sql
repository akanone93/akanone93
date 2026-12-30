-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT o.id, jsonb_build_object('offerId', o.id,
    'state', 'MARKET_OFFER_STATE_' || upper(market.offer_now(o.state, o.starts_at, o.ends_at,
        o.partner_id)),
    'budget', jsonb_build_object('currencyCode', o.currency, 'minorUnits', o.budget::text),
    'used', jsonb_build_object('currencyCode', o.currency, 'minorUnits', o.used::text),
    'reserved', jsonb_build_object('currencyCode', o.currency, 'minorUnits', o.reserved::text),
    'uses', ((SELECT count(*) FROM market.benefit AS b WHERE b.offer_id = o.id
            AND b.shop_id IS NULL AND b.state NOT IN ('cancelled', 'refused'))
        + (SELECT count(*) FROM market.coupon_use AS u
            WHERE u.offer_id = o.id AND u.state <> 'freed'))::text)::text
FROM market.offer AS o
WHERE ($1::text IS NULL OR o.id > $1)
ORDER BY o.id LIMIT $2
