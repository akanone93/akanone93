-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT staff.conflicting($1, o.rights),
    NOT EXISTS (SELECT FROM unnest(o.rights) AS r JOIN staff.known_right AS k ON k.name = r
        JOIN staff.person AS p ON p.id = $1 WHERE NOT p.person_group = ANY (k.groups)),
    $3::text::date >= $2::text::date
        AND $3::text::date <= $2::text::date + make_interval(months => $4)
FROM staff.role AS o WHERE o.code = $5
LIMIT 1
