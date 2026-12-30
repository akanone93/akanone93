-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT f.outcome, f.old_level FROM party.set_level($1, $2) AS f
)
SELECT d.outcome, d.old_level FROM done AS d
