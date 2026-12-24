-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT party.confirm_claim($1, $2, $3, $4)::text AS answer
)
SELECT d.answer FROM done AS d
