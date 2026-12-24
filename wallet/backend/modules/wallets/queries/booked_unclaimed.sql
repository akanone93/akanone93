-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT wallet.booked_unclaimed($1, $2, $3)::text AS word
)
SELECT d.word FROM done AS d
