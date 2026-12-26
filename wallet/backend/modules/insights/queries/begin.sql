-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT b.outcome, b.number FROM insight.begin_analysis($1, $2) AS b)
SELECT d.outcome, d.number FROM done AS d
