-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT savings.ask_payout($1, $2, $3, $4, $5, $6, $7, $8, $9) AS outcome)
SELECT d.outcome::text FROM done AS d
