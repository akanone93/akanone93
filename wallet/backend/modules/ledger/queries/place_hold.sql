-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT p.outcome, p.hold_id, p.available FROM ledger.place_hold($1, $2, $3, $4, $5,
        timestamptz 'epoch' + $6::bigint * interval '1 millisecond', $7, $8, $9,
        $10::bigint * interval '1 second') AS p
)
SELECT d.outcome, d.hold_id, d.available FROM done AS d
