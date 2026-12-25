-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.id, ARRAY[c.kind, c.op, c.ref, c.effect, c.state], c.content, c.class, c.amount_units, c.currency,
    c.to_ref, c.prepared_by, c.prepared_at, c.reason_sealed, c.expires_at, c.acts_at,
    c.objected_by,
    ARRAY(SELECT o.code FROM staff.role AS o WHERE o.rights && x.signers ORDER BY o.code),
    EXISTS (SELECT FROM staff.role AS o
        JOIN staff.assignment AS a ON a.role_code = o.code AND a.ended_at IS NULL
        JOIN staff.session AS s ON s.person_id = a.person_id AND s.ended_at IS NULL
        WHERE o.rights && x.signers AND s.ends_at > transaction_timestamp())
FROM staff.change AS c JOIN staff.action AS x ON x.op = c.op
WHERE c.id > $1 AND ($2::text IS NULL OR c.state = $2) AND ($3::text IS NULL OR c.kind = $3)
    AND NOT coalesce(staff.own_record(c.party_ids, $4), false)
    AND ($4::uuid IS NULL OR c.prepared_by = $4
        OR staff.holds($4, x.signers || x.preparers, NULL, NULL, NULL, NULL)
        OR (c.class >= 3 AND EXISTS (SELECT FROM staff.person AS s WHERE s.id = $4
            AND s.person_group = 'safety' AND s.state = 'active')))
ORDER BY c.id LIMIT $5
