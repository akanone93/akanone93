-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT f AS ended FROM agents.close_overdue($1, $2, $3) AS f)
SELECT d.ended FROM done AS d
