-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT e.payout, e.amount, e.state FROM agents.send_end($1, $2, $3, $4) AS e)
SELECT d.payout, d.amount, d.state FROM done AS d
