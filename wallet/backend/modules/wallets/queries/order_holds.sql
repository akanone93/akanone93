-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT d.hold_id FROM wallet.order_holds($1) AS d
)
SELECT d.hold_id FROM done AS d
