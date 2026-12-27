-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Every assignment that was taken, with whether it counts today, has begun and is over.
SELECT r.assignment, r.person, r.rights, r.ended, NOT r.ended AND NOT r.scoped
    AND (statement_timestamp() AT TIME ZONE 'UTC')::date BETWEEN r.from_day AND r.until_day,
    r.from_day <= (statement_timestamp() AT TIME ZONE 'UTC')::date,
    r.until_day < (statement_timestamp() AT TIME ZONE 'UTC')::date
FROM {module}.kit_staff_right AS r
