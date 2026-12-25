-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.id FROM risk.case_file AS c
WHERE c.subject = ANY($1::uuid[]::text[]) AND c.kind = 'screening'
    OR c.kind = 'held_movement' AND c.state <> 'decided' AND c.subject = ANY(ARRAY(
        SELECT s.movement FROM risk.screening AS s
        WHERE s.id = ANY($1) AND s.movement IS NOT NULL))
ORDER BY c.id LIMIT 10 FOR UPDATE
