-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT business.begin_debit($1, $2, $3, $4, $5) AS outcome) SELECT d.outcome FROM done AS d
