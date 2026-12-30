-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT insight.end_analysis($1, $2, $3) AS due)
SELECT d.due FROM done AS d
