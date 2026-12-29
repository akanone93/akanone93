-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
WITH done AS MATERIALIZED (SELECT movement.put_exchange($1, $2, $3, $4, $5, $6) AS answer)
SELECT FROM done AS d
