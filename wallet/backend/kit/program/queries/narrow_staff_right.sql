-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Ends an assignment, also one that was never taken, or takes rights away from it.
INSERT INTO {module}.kit_staff_right AS r
    (assignment, person, rights, from_day, until_day, scoped, ended)
VALUES ($1, $2, '{}', 'epoch', 'epoch', true, $4)
ON CONFLICT (assignment) DO UPDATE SET
    rights = ARRAY(SELECT x FROM unnest(r.rights) AS x WHERE x = ANY ($3::text[])),
    ended = r.ended OR excluded.ended
