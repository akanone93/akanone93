-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT r.id, jsonb_build_object('requestId', r.id, 'customerNo', a.customer_no,
    'state', 'MARKET_PAYMENT_STATE_' || upper(r.state),
    'amount', jsonb_build_object('currencyCode', r.currency, 'minorUnits', r.amount::text),
    'refunded', jsonb_build_object('currencyCode', r.currency, 'minorUnits',
        (SELECT coalesce(sum(f.amount), 0) FROM market.refund AS f
            WHERE f.request_id = r.id AND f.state = 'done')::text))::text
FROM market.payment_request AS r
JOIN market.access AS a ON a.party_id = r.party_id AND a.partner_id = r.partner_id
WHERE r.partner_id = $1 AND ($2::text IS NULL OR r.id > $2)
ORDER BY r.id LIMIT $3
