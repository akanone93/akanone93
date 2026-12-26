-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT staff.count_key($1, $2) AS taken)
SELECT d.taken FROM done AS d
LIMIT 1
