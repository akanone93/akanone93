-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT support.start_call($1, $2, $3, $4, $5) AS until_at)
SELECT date_trunc('milliseconds', d.until_at) FROM done AS d
