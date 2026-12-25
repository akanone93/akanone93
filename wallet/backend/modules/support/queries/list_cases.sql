-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.id, c.number, c.state, c.level, c.due, c.team, c.party_id, c.about_staff,
    c.about_team, c.opened_by
FROM support.complaint AS c
WHERE ($1::text IS NULL AND c.state <> 'closed' OR c.state = $1)
    AND ($2::integer IS NULL OR c.level = $2) AND ($3::text IS NULL OR c.team = $3)
    AND ($4::timestamptz IS NULL OR c.due < $4)
    AND ($5::uuid IS NULL OR (c.due, c.id) >
        (SELECT p.due, p.id FROM support.complaint AS p WHERE p.id = $5))
ORDER BY c.due, c.id LIMIT 201
