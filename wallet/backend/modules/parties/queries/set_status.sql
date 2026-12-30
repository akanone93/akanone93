-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT f.outcome, f.old_state, f.new_state FROM party.set_status($1, $2, $3, $4, $5) AS f
)
SELECT d.outcome, d.old_state, d.new_state FROM done AS d
