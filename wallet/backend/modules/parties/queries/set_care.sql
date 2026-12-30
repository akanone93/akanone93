-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT party.set_care($1, $2, $3, $4, $5::text::date, $6::text::date) AS answer
)
SELECT d.answer FROM done AS d
