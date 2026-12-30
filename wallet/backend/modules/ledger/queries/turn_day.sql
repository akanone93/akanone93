-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT ledger.turn_day($1::text::date) AS opened)
SELECT to_char(d.opened, 'YYYY-MM-DD') FROM done AS d
