-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT wallet_id, account_id FROM wallet.lock_of($1)
)
SELECT d.wallet_id, d.account_id FROM done AS d ORDER BY d.wallet_id
