-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO staff.person (id, name_sealed, work_email_sealed, work_phone_sealed, unit, place,
    person_group, directory_ref, party_id, state, invited_by, invited_with)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, 'invited', $10, $11)
ON CONFLICT DO NOTHING RETURNING id
