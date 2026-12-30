-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT wallet.answer($1, $2, $3, $4::bigint * interval '1 second') AS answer
)
SELECT d.answer FROM done AS d
