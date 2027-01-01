-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT a.id, a.person_id, a.role_code, a.units, a.places, a.step_units, a.step_currency,
    to_char(a.from_date, 'YYYY-MM-DD'), to_char(a.until_date, 'YYYY-MM-DD'), a.ended_at IS NOT NULL,
    ARRAY(SELECT r.right_name FROM staff.assignment_right AS r
        WHERE r.assignment_id = a.id AND r.ended_at IS NULL ORDER BY r.right_name),
    c.signed_content, p.unit
FROM staff.assignment AS a JOIN staff.change AS c ON c.id = a.change_id
JOIN staff.person AS p ON p.id = a.person_id
WHERE a.id IN (SELECT v.assignment_id FROM staff.list_version AS v WHERE v.number > $1)
ORDER BY a.id
LIMIT 100001
