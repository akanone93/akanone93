-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT coalesce(jsonb_agg(p.line ORDER BY p.row_no), '[]')::text AS outcome FROM (
    SELECT l.row_no, jsonb_strip_nulls(jsonb_build_object('row', l.row_no,
        'targetId', l.target_id, 'targetMasked', l.masked,
        'amount', CASE WHEN l.amount_minor IS NOT NULL THEN jsonb_build_object(
            'currencyCode', f.currency, 'minorUnits', l.amount_minor::text) END,
        'referenceRef', l.reference_ref, 'check', 'BUSINESS_LINE_CHECK_' || upper(l.verdict),
        'checkCodes', to_jsonb(l.codes), 'noteRef', l.note_ref, 'leftOut', l.left_out,
        'movementId', l.movement_id,
        'supplierWarning', (SELECT jsonb_build_object('savedMasked', s.masked,
            'givenMasked', l.masked, 'changedAt', to_char(s.details_since AT TIME ZONE 'UTC',
                'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'))
            FROM business.supplier s WHERE s.account_id = f.account_id
            AND s.external_ref = l.target_id AND s.state <> 'removed'
            AND s.details_hash <> l.target_hash AND l.masked IS NOT NULL),
        'reasonCode', l.reason, 'state', 'BUSINESS_LINE_STATE_' || upper(l.state))) AS line
    FROM business.file_line l JOIN business.file f ON f.id = l.file_id
    WHERE l.file_id = $1 AND l.row_no > $2 ORDER BY l.row_no LIMIT $3) AS p)
SELECT d.outcome FROM done AS d
