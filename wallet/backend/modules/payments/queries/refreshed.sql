-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH found AS MATERIALIZED (
    SELECT EXISTS (SELECT 1 FROM payment.catalogue c
        WHERE c.imported_at > transaction_timestamp() - make_interval(secs => $1::bigint)) AS fresh)
SELECT fresh FROM found
