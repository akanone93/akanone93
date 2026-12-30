-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO lending.decision (application_id, number, application_version, inputs, rule_version,
    product_version, score_reference, result, approved_amount, approved_term, reasons,
    decided_by, second_by, note_ref)
SELECT s.j->>'application_id', 1 + (SELECT count(*)::integer FROM lending.decision AS d
        WHERE d.application_id = s.j->>'application_id'),
    (s.j->>'application_version')::integer, s.j->'inputs', (s.j->>'rule_version')::integer,
    (s.j->>'product_version')::integer, s.j->>'score_reference', s.j->>'result',
    (s.j->>'approved_amount')::bigint, (s.j->>'approved_term')::integer, s.j->'reasons',
    s.j->>'decided_by', s.j->>'second_by', s.j->>'note_ref'
FROM (SELECT $1::text::jsonb AS j) AS s
