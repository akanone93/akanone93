-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT party.add_document($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)::text AS answer
)
SELECT d.answer FROM done AS d
