-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT wallet_id, owner_ref, dormant_on FROM wallet.notice_dormancy($1, $2, $3)
)
SELECT d.wallet_id, d.owner_ref, d.dormant_on FROM done AS d
