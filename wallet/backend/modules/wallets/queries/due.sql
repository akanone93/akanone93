-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT d.restriction_id, d.remaining, d.collected, d.ends_ms FROM wallet.due($1) AS d
)
SELECT d.restriction_id, d.remaining, d.collected, d.ends_ms FROM done AS d
