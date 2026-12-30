-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT wallet.failed_estate($1, $2)::text AS word
)
SELECT d.word FROM done AS d
