-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT coalesce(jsonb_agg(jsonb_build_object('row', l.row_no, 'target', l.target_id,
    'amount', l.amount_minor, 'reference', l.reference_ref) ORDER BY l.row_no), '[]')::text AS outcome
FROM business.file_line l WHERE l.file_id = $1 AND NOT l.left_out AND l.verdict <> 'faulty')
SELECT d.outcome FROM done AS d
