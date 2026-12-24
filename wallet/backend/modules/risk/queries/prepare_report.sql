-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO risk.suspicion_report (id, case_id, parties, movements, grounds, note_ref,
    prepared_by, due_at)
SELECT $1, c.id, c.parties,
    ARRAY(SELECT DISTINCT u.m FROM risk.alert AS a CROSS JOIN unnest(a.movements) AS u (m)
        WHERE a.case_id = c.id ORDER BY u.m LIMIT 500),
    coalesce(nullif(ARRAY(SELECT DISTINCT a.rule_id FROM risk.alert AS a WHERE a.case_id = c.id
        ORDER BY a.rule_id LIMIT 100), '{}'),
        CASE c.kind WHEN 'screening' THEN '{screening_match}'::text[] ELSE '{staff}' END),
    $3, $4, transaction_timestamp() + $5::bigint * interval '1 second'
FROM risk.case_file AS c WHERE c.id = $2
