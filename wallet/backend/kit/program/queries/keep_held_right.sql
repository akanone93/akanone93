-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Before an assignment ends or narrows: that the person has held a right of access
-- administration stays in the book, as an ended row of its own (STF-060).
INSERT INTO {module}.kit_staff_right
    (assignment, person, rights, from_day, until_day, scoped, ended)
SELECT md5(r.assignment::text || x.name)::uuid, r.person, ARRAY[x.name], r.from_day, r.until_day,
    r.scoped, true
FROM {module}.kit_staff_right AS r CROSS JOIN unnest(r.rights) AS x (name)
WHERE r.assignment = $1 AND x.name IN ('wallet.staff.administer', 'wallet.staff.rights')
    AND ($3 OR NOT x.name = ANY ($2::text[]))
ON CONFLICT (assignment) DO NOTHING
