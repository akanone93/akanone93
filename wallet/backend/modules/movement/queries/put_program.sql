-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT movement.put_program($1, $2, $3, $4, $5, $6) AS answer
)
SELECT d.answer FROM done AS d
