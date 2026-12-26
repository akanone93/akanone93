-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT wallet.fix_period($1, $2::text::date, $3::text::date) AS answer
)
SELECT d.answer FROM done AS d
