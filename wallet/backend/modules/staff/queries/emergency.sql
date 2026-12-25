-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT e.id, e.person_id, e.cell_id, e.procedure, e.reason_sealed,
    ARRAY(SELECT s.person_id FROM staff.signature AS s WHERE s.change_id = e.id AND NOT s.void
        AND s.person_id <> e.requested_by ORDER BY s.person_id),
    e.from_at, e.until_at, e.result, e.checked_by, e.version
FROM staff.emergency AS e WHERE e.id = $1
LIMIT 1
