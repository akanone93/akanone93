-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT k.outcome, k.first_answer FROM support.take_key($1, $2, $3, $4, $5) AS k)
SELECT d.outcome, d.first_answer FROM done AS d
