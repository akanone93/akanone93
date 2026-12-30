-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT party.merge_execute($1, $2, $3, $4, $5, $6, $7, $8, $9)::text AS answer
)
SELECT d.answer FROM done AS d
