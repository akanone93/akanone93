-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT l.scope FROM market.lock_shared($1, $2) AS l)
SELECT d.scope FROM done AS d LIMIT 6
