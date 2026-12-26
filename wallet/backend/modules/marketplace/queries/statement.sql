-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH days AS (
    SELECT (($2::text)::date)::timestamp AT TIME ZONE 'UTC'
            - make_interval(mins => ($4::bigint)::integer) AS first,
        (($3::text)::date + 1)::timestamp AT TIME ZONE 'UTC'
            - make_interval(mins => ($4::bigint)::integer) AS past
), moved AS (
    SELECT r.amount - r.discount AS paid, 0::bigint AS back, r.fee FROM market.payment_request AS r, days AS d
    WHERE r.partner_id = $1 AND r.state = 'paid'
        AND r.finished_at >= d.first AND r.finished_at < d.past
    UNION ALL
    SELECT c.amount, 0, c.fee FROM market.charge AS c, days AS d
    WHERE c.partner_id = $1 AND c.state = 'done'
        AND c.finished_at >= d.first AND c.finished_at < d.past
    UNION ALL
    SELECT 0, f.amount, f.fee FROM market.refund AS f
    JOIN market.payment_request AS r ON r.id = f.request_id, days AS d
    WHERE r.partner_id = $1 AND f.state = 'done'
        AND f.finished_at >= d.first AND f.finished_at < d.past
), sums AS (
    SELECT coalesce(sum(m.paid), 0) AS paid, coalesce(sum(m.back), 0) AS back,
        coalesce(sum(m.fee), 0) AS fee
    FROM moved AS m
)
SELECT jsonb_build_object(
    'payments', jsonb_build_object('currencyCode', p.currency, 'minorUnits', s.paid::text),
    'refunds', jsonb_build_object('currencyCode', p.currency, 'minorUnits', s.back::text),
    'fees', jsonb_build_object('currencyCode', p.currency, 'minorUnits', s.fee::text),
    'net', jsonb_build_object('currencyCode', p.currency, 'minorUnits',
        (s.paid - s.back - s.fee)::text))::text
FROM market.partner AS p, sums AS s
WHERE p.id = $1 AND p.currency IS NOT NULL
LIMIT 1
