-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT ledger.extend_hold($1, timestamptz 'epoch' + $2::bigint * interval '1 millisecond', $3,
        $4, $5::bigint * interval '1 second') AS outcome
)
SELECT d.outcome FROM done AS d
