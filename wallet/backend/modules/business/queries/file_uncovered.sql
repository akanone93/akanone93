-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT business.uncovered_file($1, $2::text::date) AS outcome) SELECT d.outcome FROM done AS d
