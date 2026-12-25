-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT market.finish_refund($1, $2, $3, $4) AS word)
SELECT d.word FROM done AS d
