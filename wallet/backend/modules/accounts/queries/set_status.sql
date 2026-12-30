-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT accounts.set_status($1, $2, $3, $4, $5, $6) AS changed)
SELECT d.changed FROM done AS d
