-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT f.id FROM party.put_accounts($1, $2, $3, $4, $5, $6, $7, $8, $9, $10) AS f
)
SELECT d.id FROM done AS d
LIMIT 500
