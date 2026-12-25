-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- Complaints and disputes by their date; disputes have no team and no second level.
WITH place AS (
    SELECT p.due, p.id FROM support.complaint AS p WHERE p.id = $5
    UNION ALL
    SELECT coalesce(x.new_due_at, x.due_at), x.id FROM support.dispute AS x WHERE x.id = $5)
SELECT u.id, u.number, u.state, u.level, u.due, u.team, u.party_id, u.about_staff,
    u.about_team, u.opened_by, u.what, u.other_party_id
FROM ((SELECT c.id, c.number, c.state, c.level, c.due, c.team, c.party_id, c.about_staff,
            c.about_team, c.opened_by, 'complaint' AS what, NULL::uuid AS other_party_id
        FROM support.complaint AS c
        WHERE ($1::text IS NULL AND c.state <> 'closed' OR c.state = $1)
            AND ($2::integer IS NULL OR c.level = $2) AND ($3::text IS NULL OR c.team = $3)
            AND ($4::timestamptz IS NULL OR c.due < $4)
            AND ($5::uuid IS NULL OR (c.due, c.id) > (SELECT w.due, w.id FROM place AS w))
        ORDER BY c.due, c.id LIMIT 201)
    UNION ALL
    (SELECT d.id, d.number, d.state, 1, coalesce(d.new_due_at, d.due_at), NULL::text,
            d.party_id, NULL::text, NULL::text, d.opened_by, 'dispute', d.other_party_id
        FROM support.dispute AS d
        WHERE ($1::text IS NULL AND d.state <> 'closed' OR d.state = $1)
            AND ($2::integer IS NULL OR $2 = 1) AND $3::text IS NULL
            AND ($4::timestamptz IS NULL OR coalesce(d.new_due_at, d.due_at) < $4)
            AND ($5::uuid IS NULL OR (coalesce(d.new_due_at, d.due_at), d.id)
                > (SELECT w.due, w.id FROM place AS w))
        ORDER BY coalesce(d.new_due_at, d.due_at), d.id LIMIT 201)) AS u
ORDER BY u.due, u.id LIMIT 201
