-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT wallet.restrict($1, $2, $3, $4, $5, $6, $7, to_timestamp($8::bigint / 1000.0), $9::text::date, $10, $11, $12) AS answer
)
SELECT d.answer FROM done AS d
