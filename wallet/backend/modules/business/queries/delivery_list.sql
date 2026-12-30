-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT jsonb_build_object('deliveries', coalesce(jsonb_agg(jsonb_strip_nulls(
        jsonb_build_object('deliveryId', d.id, 'target',
            'BUSINESS_DELIVERY_TARGET_' || upper(d.target), 'format',
            'BUSINESS_EXPORT_FORMAT_' || upper(d.format), 'daily', d.daily,
            'lastResult', CASE WHEN l.done_at IS NOT NULL THEN 'delivered'
                WHEN l.failing_since IS NOT NULL THEN 'failed' END,
            'lastAt', to_char(coalesce(l.done_at, l.failing_since) AT TIME ZONE 'UTC',
                'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'))) ORDER BY d.target), '[]'::jsonb),
    'asOf', to_char(transaction_timestamp() AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'))::text
FROM business.delivery d LEFT JOIN LATERAL (
    SELECT r.done_at, r.failing_since FROM business.delivery_run r
    WHERE r.account_id = d.account_id AND r.target = d.target
        AND (r.done_at IS NOT NULL OR r.failing_since IS NOT NULL)
    ORDER BY coalesce(r.done_at, r.failing_since) DESC LIMIT 1) AS l ON true
WHERE d.account_id = $1
LIMIT 1
