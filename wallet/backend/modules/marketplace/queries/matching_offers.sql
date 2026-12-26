-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- What can apply is chosen before the bound; one row more than the bound tells of a cut.
SELECT o.id, coalesce(o.coupon_kind, o.benefit)
FROM market.offer AS o
WHERE o.movement_type = $1 AND o.amount_currency = $3 AND o.state <> 'ended'
    AND o.ends_at > ($2::text)::timestamptz AND o.starts_at <= ($2::text)::timestamptz
    AND o.min_amount <= $4 AND coalesce(o.max_amount, $4) >= $4
    AND o.coupon_kind IS DISTINCT FROM 'common'
    AND (o.benefit = 'coupon' OR o.partner_id IS NULL OR o.partner_id =
        (SELECT r.partner_id FROM market.payment_request AS r WHERE r.movement_id = $5))
    AND (o.level IS NULL OR o.level = $6)
    AND (o.segment IS NULL OR o.segment = ANY ($7))
    AND o.tags <@ $8
ORDER BY o.id LIMIT 201
