-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT accounts.count_verification($1, $2) AS allowed)
SELECT d.allowed FROM done AS d
