-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT movement.put_counter($1, $2, $3, $4, $5, $6, $7) AS answer)
SELECT FROM done AS d
