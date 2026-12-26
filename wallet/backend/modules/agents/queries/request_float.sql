-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT f.outcome, f.answer FROM agents.request_float($1, $2, $3, $4, $5, $6, $7, $8) AS f)
SELECT d.outcome, d.answer FROM done AS d
