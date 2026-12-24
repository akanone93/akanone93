-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT v.id, v.assignment_id, v.person_id, v.unit, v.right_name, v.due_at, v.reviewer_id, v.decision,
    v.decided_at
FROM staff.review AS v WHERE v.unit = $1 AND v.id > $2 ORDER BY v.id LIMIT $3
