-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT coalesce(jsonb_agg(jsonb_build_object('row', l.row_no,
    'target', l.target_id, 'amount', l.amount_minor, 'reference', l.reference_ref,
    'hash', l.target_hash) ORDER BY l.row_no), '[]')::text AS outcome
FROM business.file_line l WHERE l.file_id = $1 AND CASE WHEN $2
    THEN l.state IN ('failed', 'refused') ELSE NOT l.left_out AND l.verdict <> 'faulty' END)
SELECT d.outcome FROM done AS d
