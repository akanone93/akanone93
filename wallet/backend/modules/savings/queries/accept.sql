-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT savings.accept($1, $2, $3, decode($4, 'hex')) AS outcome)
SELECT d.outcome FROM done AS d
