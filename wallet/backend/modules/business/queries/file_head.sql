-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT jsonb_build_object('account', f.account_id, 'organisation', a.party_id,
    'creator', f.creator_id, 'wallet', f.source_wallet, 'state', f.state, 'number', f.number,
    'total', f.total_minor, 'currency', f.currency, 'content_hash', f.content_hash,
    'fee', f.fee_minor, 'reason', f.reason, 'execute_on', f.execute_on,
    'good', n.good, 'warnings', n.warnings, 'faulty', n.faulty, 'largest', n.largest,
    'format', f.format, 'copy_of', f.copy_of, 'copy_failed', f.copy_failed, 'kind', f.kind,
    'fault_rows', (SELECT coalesce(jsonb_agg(l.row_no ORDER BY l.row_no), '[]')
        FROM business.file_line l WHERE l.file_id = f.id AND f.state = 'rejected'),
    'supplier_bad', EXISTS (SELECT 1 FROM business.file_line l JOIN business.supplier s
        ON s.account_id = f.account_id AND s.external_ref = l.target_id
        WHERE l.file_id = f.id AND NOT l.left_out
        AND (s.state <> 'active' OR s.details_hash <> l.target_hash)),
    'file', CASE WHEN f.currency IS NOT NULL THEN jsonb_strip_nulls(jsonb_build_object('fileId', f.id,
        'kind', 'BUSINESS_FILE_KIND_' || upper(f.kind), 'format', 'BUSINESS_FILE_FORMAT_' || upper(f.format),
        'state', 'BUSINESS_FILE_STATE_' || upper(f.state), 'sourceWallet', f.source_wallet,
        'executeOn', f.execute_on, 'number', f.number,
        'total', jsonb_build_object('currencyCode', f.currency, 'minorUnits', f.total_minor::text),
        'feeTotal', CASE WHEN f.fee_minor IS NOT NULL THEN jsonb_build_object(
            'currencyCode', f.currency, 'minorUnits', f.fee_minor::text) END,
        'warnings', n.warnings, 'faulty', n.faulty, 'leftOut', n.left_out,
        'fileHash', f.file_hash, 'itemsHash', f.items_hash,
        'orderId', (SELECT o.id FROM business.orders o WHERE o.content_id = f.id))) END)::text AS outcome
FROM business.file f JOIN business.account a ON a.id = f.account_id
CROSS JOIN LATERAL (SELECT
        count(*) FILTER (WHERE NOT l.left_out AND l.verdict = 'good')::int AS good,
        count(*) FILTER (WHERE NOT l.left_out AND l.verdict = 'warning')::int AS warnings,
        count(*) FILTER (WHERE NOT l.left_out AND l.verdict = 'faulty')::int AS faulty,
        count(*) FILTER (WHERE l.left_out)::int AS left_out,
        coalesce(max(l.amount_minor) FILTER (WHERE NOT l.left_out), 0) AS largest
    FROM business.file_line l WHERE l.file_id = f.id) AS n
WHERE f.id = $1 AND ($2::text IS NULL OR f.account_id = $2))
SELECT d.outcome FROM done AS d
