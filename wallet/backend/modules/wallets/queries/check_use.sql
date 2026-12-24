-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT d.outcome, d.reason_class FROM wallet.check_use($1, $2, $3, $4, $5) AS d
)
SELECT d.outcome, d.reason_class FROM done AS d
