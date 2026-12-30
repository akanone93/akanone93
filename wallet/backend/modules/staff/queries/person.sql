-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.id, p.name_sealed, p.work_email_sealed, p.work_phone_sealed, p.unit, p.place, p.person_group,
    p.directory_ref, p.party_id, p.state, p.version, p.last_signed_in_at
FROM staff.person AS p WHERE p.id = $1
LIMIT 1
