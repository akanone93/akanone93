-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT a.role_code, r.person_id, r.right_name, r.last_used_at
FROM staff.assignment AS a
JOIN staff.assignment_right AS r ON r.assignment_id = a.id AND r.ended_at IS NULL
WHERE a.role_code = ANY ($1) AND a.ended_at IS NULL AND r.noticed_at IS NOT NULL
ORDER BY a.role_code, r.person_id, r.right_name
LIMIT 10000
