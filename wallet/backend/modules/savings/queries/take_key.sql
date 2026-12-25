-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT t.outcome, t.first_answer FROM savings.take_key($1, $2, $3, $4) AS t
)
SELECT d.outcome, d.first_answer FROM done AS d
