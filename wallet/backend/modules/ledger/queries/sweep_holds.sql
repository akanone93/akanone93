-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT s.hold_id, s.movement_id, s.kind, s.amount, s.currency, s.expires_at
    FROM ledger.sweep_holds($1) AS s
)
SELECT d.hold_id, d.movement_id, d.kind, d.amount, d.currency,
    (extract(epoch FROM d.expires_at) * 1000)::bigint
FROM done AS d
