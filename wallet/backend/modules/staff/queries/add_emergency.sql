-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT staff.add_emergency($1, $2, $3, $4, $5, $6, $7, $8) AS word)
SELECT d.word FROM done AS d
