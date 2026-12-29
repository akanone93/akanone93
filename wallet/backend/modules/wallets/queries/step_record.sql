-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT d.outcome, d.key, d.state, d.ref, d.booked
    FROM wallet.step_record($1, $2, $3, $4, $5) AS d
)
SELECT d.outcome, d.key, d.state, d.ref, d.booked FROM done AS d
