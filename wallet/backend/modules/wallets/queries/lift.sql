-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT d.outcome, d.wallet_id FROM wallet.lift($1, $2, $3, $4, $5) AS d
)
SELECT d.outcome, d.wallet_id FROM done AS d
