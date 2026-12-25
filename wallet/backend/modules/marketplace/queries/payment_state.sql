-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT jsonb_strip_nulls(jsonb_build_object(
    'state', 'MARKET_PAYMENT_STATE_' || upper(CASE WHEN r.state IN ('open', 'reviewing')
        AND r.expires_at <= transaction_timestamp() THEN 'expired' ELSE r.state END),
    'movementId', r.movement_id,
    'refunded', jsonb_build_object('currencyCode', r.currency, 'minorUnits',
        (SELECT coalesce(sum(f.amount), 0) FROM market.refund AS f
            WHERE f.request_id = r.id AND f.state = 'done')::text)))::text
FROM market.payment_request AS r WHERE r.id = $1 AND r.partner_id = $2
LIMIT 1
