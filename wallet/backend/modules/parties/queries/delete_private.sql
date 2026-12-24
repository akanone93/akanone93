-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT f.id FROM party.delete_private($1, $2, $3) AS f
)
SELECT d.id FROM done AS d
LIMIT 1000
