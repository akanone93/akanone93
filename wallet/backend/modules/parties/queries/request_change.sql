-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT f.outcome, f.effective FROM party.request_change($1, $2, $3, $4, $5) AS f
)
SELECT d.outcome, d.effective FROM done AS d
