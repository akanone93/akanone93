-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT l.allowed, l.counted FROM transfer.count_lookup($1, $2, $3, $4) AS l)
SELECT d.allowed, d.counted FROM done AS d
