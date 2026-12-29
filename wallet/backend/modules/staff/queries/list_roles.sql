-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT o.code, o.rights, o.version,
    ARRAY(SELECT DISTINCT a.person_id FROM staff.assignment AS a
        WHERE a.role_code = o.code AND a.ended_at IS NULL ORDER BY a.person_id),
    ARRAY(SELECT p.code FROM staff.role AS p WHERE p.code <> o.code AND EXISTS (
        SELECT FROM staff.conflict AS c WHERE (c.first = ANY (o.rights) AND c.second = ANY (p.rights))
            OR (c.second = ANY (o.rights) AND c.first = ANY (p.rights))) ORDER BY p.code)
FROM staff.role AS o WHERE o.code > $1 ORDER BY o.code LIMIT $2
