-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.kind, c.subject, c.party, c.state, c.assigned_to, c.proposed_by, c.revision, c.due_at
FROM risk.case_file AS c
WHERE c.id = $1 AND c.kind NOT IN ('aml', 'insider')
    AND NOT EXISTS (SELECT 1 FROM risk.staff_link AS l
        WHERE l.staff = $2 AND l.own_party = ANY(c.parties))
LIMIT 1
