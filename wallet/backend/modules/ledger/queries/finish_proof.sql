-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT f.account_id, f.old_status
    FROM ledger.finish_proof($1, $2, $3, $4, $5, $6, $7, $8) AS f)
SELECT d.account_id, d.old_status FROM done AS d
