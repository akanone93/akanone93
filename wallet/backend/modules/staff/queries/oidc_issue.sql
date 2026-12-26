-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT staff.oidc_issue($1, $2, $3, $4, $5, $6) AS code)
SELECT d.code FROM done AS d
