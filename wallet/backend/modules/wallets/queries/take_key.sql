-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT d.outcome, d.first_answer FROM wallet.take_key($1, $2, $3, $4) AS d
)
SELECT d.outcome, d.first_answer FROM done AS d
