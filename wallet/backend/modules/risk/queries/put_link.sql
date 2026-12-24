-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO risk.staff_link (staff, own_party, related, first_staff, second_staff)
VALUES ($1, $2, $3, $4, $5)
ON CONFLICT (staff) DO UPDATE SET own_party = excluded.own_party, related = excluded.related,
    first_staff = excluded.first_staff, second_staff = excluded.second_staff
