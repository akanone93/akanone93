-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT insight.advance($1, $2, $3, $4, $5) AS moved)
SELECT d.moved FROM done AS d
