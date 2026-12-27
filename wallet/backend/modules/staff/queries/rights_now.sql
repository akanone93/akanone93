-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT r.right_name FROM staff.session AS s
JOIN staff.person AS p ON p.id = s.person_id
JOIN staff.assignment_right AS r ON r.person_id = p.id
JOIN staff.assignment AS a ON a.id = r.assignment_id
JOIN staff.role AS o ON o.code = a.role_code
WHERE s.id = $1 AND s.ended_at IS NULL AND p.state = 'active' AND r.ended_at IS NULL
    AND a.ended_at IS NULL AND r.right_name = ANY (o.rights)
    AND a.from_date <= (transaction_timestamp() AT TIME ZONE 'UTC')::date
    AND a.until_date >= (transaction_timestamp() AT TIME ZONE 'UTC')::date
    AND (cardinality(a.units) = 0 OR p.unit = ANY (a.units))
    AND (cardinality(a.places) = 0 OR p.place = ANY (a.places))
UNION
SELECT x.name FROM staff.session AS s
CROSS JOIN (VALUES ('wallet.staff.administer'), ('wallet.staff.rights')) AS x (name)
WHERE s.id = $1 AND s.ended_at IS NULL AND staff.stands_in(s.person_id, x.name)
ORDER BY 1 LIMIT 200
