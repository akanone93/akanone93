-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.id, c.kind, c.subject, c.party, c.state, c.assigned_to, c.revision, c.due_at
FROM risk.case_file AS c
WHERE c.kind = ANY($2) AND ($3::text IS NULL OR c.state = $3)
    AND ($4::text IS NULL OR c.assigned_to = $4) AND ($5::uuid IS NULL OR c.id > $5)
    AND NOT EXISTS (SELECT 1 FROM risk.staff_link AS l
        WHERE l.staff = $1 AND l.own_party = ANY(c.parties))
ORDER BY c.id LIMIT $6
