-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH page AS (SELECT f.id, f.account_id, f.kind, f.format, f.state, f.source_wallet, f.execute_on,
        f.number, f.currency, f.total_minor, f.fee_minor, f.file_hash, f.items_hash
    FROM business.file f
    WHERE f.account_id = $1 AND f.currency IS NOT NULL
    AND ($2::text IS NULL OR f.state = $2) AND ($3::text[] IS NULL OR f.source_wallet = ANY ($3)
        OR (f.kind = 'salaries' AND f.source_wallet = ANY ($5::text[])))
    AND f.id > coalesce($4, '') ORDER BY f.id LIMIT 101),
shown AS (SELECT id, kind, format, state, source_wallet, execute_on, number, currency,
    total_minor, kind = 'salaries' AND NOT source_wallet = ANY (coalesce($5::text[], '{}'))
        AS hidden,
    fee_minor, file_hash, items_hash FROM page ORDER BY id LIMIT 100)
SELECT jsonb_strip_nulls(jsonb_build_object('files', coalesce((SELECT jsonb_agg(jsonb_strip_nulls(jsonb_build_object('fileId', s.id,
        'kind', 'BUSINESS_FILE_KIND_' || upper(s.kind), 'format', 'BUSINESS_FILE_FORMAT_' || upper(s.format),
        'state', 'BUSINESS_FILE_STATE_' || upper(s.state), 'sourceWallet', s.source_wallet,
        'executeOn', s.execute_on, 'number', s.number,
        'total', jsonb_build_object('currencyCode', s.currency, 'minorUnits', s.total_minor::text),
        'feeTotal', CASE WHEN s.fee_minor IS NOT NULL AND NOT s.hidden THEN jsonb_build_object(
            'currencyCode', s.currency, 'minorUnits', s.fee_minor::text) END,
        'warnings', CASE WHEN s.hidden THEN 0 ELSE n.warnings END,
        'faulty', CASE WHEN s.hidden THEN 0 ELSE n.faulty END,
        'leftOut', CASE WHEN s.hidden THEN 0 ELSE n.left_out END,
        'fileHash', CASE WHEN NOT s.hidden THEN s.file_hash END,
        'itemsHash', CASE WHEN NOT s.hidden THEN s.items_hash END,
        'orderId', (SELECT o.id FROM business.orders o WHERE o.content_id = s.id)))
        ORDER BY s.id) FROM shown s CROSS JOIN LATERAL (SELECT
        count(*) FILTER (WHERE NOT l.left_out AND l.verdict = 'good')::int AS good,
        count(*) FILTER (WHERE NOT l.left_out AND l.verdict = 'warning')::int AS warnings,
        count(*) FILTER (WHERE NOT l.left_out AND l.verdict = 'faulty')::int AS faulty,
        count(*) FILTER (WHERE l.left_out)::int AS left_out,
        coalesce(max(l.amount_minor) FILTER (WHERE NOT l.left_out), 0) AS largest
    FROM business.file_line l WHERE l.file_id = s.id) AS n), '[]'::jsonb),
    'nextPageToken', CASE WHEN (SELECT count(*) FROM page) > 100
        THEN (SELECT max(id) FROM shown) END,
    'asOf', to_char(transaction_timestamp() AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"')))::text
LIMIT 1
