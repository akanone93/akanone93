-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT business.debit_returned($1, $2, $3, $4)::text AS outcome) SELECT d.outcome FROM done AS d
