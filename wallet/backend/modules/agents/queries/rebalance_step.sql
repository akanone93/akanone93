-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT f.outcome, f.answer FROM agents.rebalance_step($1::text::uuid, $2, $3, $4, $5) AS f)
SELECT d.outcome, d.answer FROM done AS d
