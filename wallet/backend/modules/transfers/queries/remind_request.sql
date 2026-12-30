-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

WITH done AS MATERIALIZED (SELECT transfer.remind_request($1, $2) AS v)
SELECT d.v FROM done AS d
