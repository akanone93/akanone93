-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT wallet.claim_unclaimed($1, $2, $3, $4, $5, $6)::text AS word
)
SELECT d.word FROM done AS d
