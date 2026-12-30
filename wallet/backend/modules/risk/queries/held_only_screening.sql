-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT coalesce(bool_and(d.held = ARRAY['SCREENING_UNCLEAR']
    AND cardinality(d.rules) = 0), false)
    AND NOT EXISTS (SELECT 1 FROM risk.case_file AS c
        WHERE c.subject = $1 AND c.kind = 'held_movement' AND c.state <> 'decided'
            AND c.covered <> ARRAY['SCREENING_UNCLEAR'])
FROM (SELECT held, rules FROM risk.decision
    WHERE subject = $1 AND decision = 'hold' ORDER BY at DESC LIMIT 1) AS d
LIMIT 1
