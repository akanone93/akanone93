-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- An assignment is taken once; afterwards it only narrows or ends.
INSERT INTO {module}.kit_staff_right AS r
    (assignment, person, rights, from_day, until_day, scoped, ended)
VALUES ($1, $2, $3, $4::text::date, $5::text::date, $6, false)
ON CONFLICT (assignment) DO NOTHING
