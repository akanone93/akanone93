-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT party.set_matching_consent($1, $2)::text AS answer
)
SELECT d.answer FROM done AS d
