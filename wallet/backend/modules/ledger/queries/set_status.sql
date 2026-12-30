-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT s.outcome, s.old_status FROM ledger.set_status($1, $2, $3, $4) AS s
)
SELECT d.outcome, d.old_status FROM done AS d
