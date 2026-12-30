-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT party.cancel_death($1, $2, $3) AS outcome
)
SELECT d.outcome FROM done AS d
