-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT wallet.set_signing($1, $2, $3, $4) AS answer
)
SELECT d.answer FROM done AS d
