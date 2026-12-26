-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT f AS got FROM agents.registration_credited($1, $2, $3, $4, $5, $6, $7) AS f)
SELECT d.got FROM done AS d
