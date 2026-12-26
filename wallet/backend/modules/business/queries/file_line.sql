-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT jsonb_build_object('target', l.target_id, 'amount', l.amount_minor,
    'reference', l.reference_ref)::text AS outcome
FROM business.file_line l WHERE l.file_id = $1 AND l.row_no = $2)
SELECT d.outcome FROM done AS d
