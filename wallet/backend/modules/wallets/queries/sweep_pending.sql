-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT d.wallet_id, d.account_id, d.owner_ref FROM wallet.sweep_pending($1::bigint * interval '1 second', $2, $3) AS d
)
SELECT d.wallet_id, d.account_id, d.owner_ref FROM done AS d
