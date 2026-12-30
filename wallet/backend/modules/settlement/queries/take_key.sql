-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT k.outcome, k.first_answer
    FROM settlement.take_key($1, $2, $3, $4) AS k)
SELECT d.outcome, d.first_answer FROM done AS d
