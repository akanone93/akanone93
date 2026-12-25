-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT wallet.booked_estate($1, $2, $3, $4)::text AS word
)
SELECT d.word FROM done AS d
