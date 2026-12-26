-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT savings.invite($1, $2, $3, $4, $5, $6) AS outcome)
SELECT d.outcome FROM done AS d
