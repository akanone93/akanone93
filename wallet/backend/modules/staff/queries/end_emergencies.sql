-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT x.id FROM staff.end_emergencies() AS x (id))
SELECT e.id, e.person_id, e.procedure
FROM done AS d JOIN staff.emergency AS e ON e.id = d.id
