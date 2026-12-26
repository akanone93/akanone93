-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH reported AS (
    SELECT coalesce(sum(h.calls), 0) AS calls, coalesce(sum(h.errors), 0) AS errors,
        coalesce(sum(h.complaints), 0) AS complaints
    FROM market.mini_app AS a JOIN market.health_report AS h ON h.mini_app_id = a.id
    WHERE a.partner_id = $1 AND h.received_at > transaction_timestamp() - interval '24 hours'
), asked AS (
    SELECT count(*) AS requests, count(*) FILTER (WHERE r.state = 'paid') AS paid,
        count(*) FILTER (WHERE r.state IN ('paid', 'not_paid')) AS ended
    FROM market.payment_request AS r
    WHERE r.partner_id = $1 AND r.created_at > transaction_timestamp() - interval '24 hours'
)
SELECT jsonb_strip_nulls(jsonb_build_object('calls', reported.calls::text, 'errors', reported.errors::text,
    'complaints', reported.complaints::text, 'paymentRequests', asked.requests::text,
    'paymentSuccess', jsonb_build_object('value',
        coalesce(asked.paid * 1000000 / nullif(asked.ended, 0), 0)),
    'availability', jsonb_build_object('value', coalesce(
        div((reported.calls - reported.errors) * 1000000, nullif(reported.calls, 0)), 0)),
    'serviceLevels', CASE WHEN p.level_availability IS NOT NULL THEN jsonb_build_object(
        'availability', jsonb_build_object('value', p.level_availability),
        'errors', jsonb_build_object('value', p.level_errors),
        'paymentSuccess', jsonb_build_object('value', p.level_success),
        'complaints', p.level_complaints::text) END,
    'missed', market.levels_missed(p.id, 86400)))::text
FROM reported, asked, market.partner AS p WHERE p.id = $1
LIMIT 1
