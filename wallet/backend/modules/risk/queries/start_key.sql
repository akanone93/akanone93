-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT risk.start_key($1, $2, $3, $4) AS held)
SELECT d.held FROM done AS d
