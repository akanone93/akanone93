-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT party.report_death($1, $2, $3)::text AS answer
)
SELECT d.answer FROM done AS d
