-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT a.outcome, a.first_by, a.paid
    FROM support.ask_compensation($1, $2, $3, $4, $5) AS a)
SELECT d.outcome, d.first_by, d.paid FROM done AS d
