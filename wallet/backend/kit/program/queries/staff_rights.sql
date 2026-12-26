-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Every assignment that was taken, with whether it counts today.
SELECT r.assignment, r.person, r.rights, r.ended, NOT r.ended AND NOT r.scoped
    AND (statement_timestamp() AT TIME ZONE 'UTC')::date BETWEEN r.from_day AND r.until_day
FROM {module}.kit_staff_right AS r
