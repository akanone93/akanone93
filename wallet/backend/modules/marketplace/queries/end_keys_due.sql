-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT f.partner FROM market.end_keys_due($1) AS f)
SELECT d.partner FROM done AS d
