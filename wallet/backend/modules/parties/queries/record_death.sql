-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT f.outcome, f.old_state FROM party.record_death($1, $2, $3) AS f
)
SELECT d.outcome, d.old_state FROM done AS d
