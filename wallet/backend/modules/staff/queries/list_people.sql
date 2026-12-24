-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.id, p.name_sealed, p.work_email_sealed, p.work_phone_sealed, p.unit, p.place, p.person_group,
    p.directory_ref, p.party_id, p.state, p.version, p.last_signed_in_at
FROM staff.person AS p
WHERE p.id > $3 AND ($1::text IS NULL OR p.unit = $1) AND ($2::text IS NULL OR p.state = $2)
ORDER BY p.id LIMIT $4
