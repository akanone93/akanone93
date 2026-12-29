-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

WITH done AS MATERIALIZED (SELECT transfer.end_run($1, $2, $3, $4, $5, $6, $7)::text AS v)
SELECT d.v FROM done AS d
