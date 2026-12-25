-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT e.id, e.person_id, e.cell_id, e.procedure, e.reason_sealed,
    ARRAY(SELECT s.person_id FROM staff.signature AS s WHERE s.change_id = e.id AND NOT s.void
        AND s.person_id <> e.requested_by ORDER BY s.person_id),
    e.from_at, e.until_at, e.result, e.checked_by, e.version
FROM staff.emergency AS e JOIN staff.person AS p ON p.id = e.person_id
WHERE e.id > $1 AND (e.person_id = $2 OR e.requested_by = $2
    OR staff.holds($2, ARRAY['wallet.staff.emergency_approve'], NULL, NULL, NULL, NULL)
    -- The head of the unit of the person, also with a right that names no unit (STF-042).
    OR (staff.holds($2, ARRAY['wallet.staff.review'], p.unit, p.place, NULL, NULL)
        AND EXISTS (SELECT FROM staff.person AS h WHERE h.id = $2 AND h.unit = p.unit)))
ORDER BY e.id LIMIT $3
