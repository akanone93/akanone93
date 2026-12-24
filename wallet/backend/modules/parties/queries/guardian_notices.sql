-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT f.id, f.ward, f.ends_on FROM party.guardian_notices($1, $2) AS f
)
SELECT d.id, d.ward, d.ends_on FROM done AS d
LIMIT 100
