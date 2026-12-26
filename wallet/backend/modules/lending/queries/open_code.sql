-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

WITH done AS MATERIALIZED (SELECT lending.open_code($1, nullif($2, ''), $3, $4) AS id)
SELECT d.id::text FROM done AS d
