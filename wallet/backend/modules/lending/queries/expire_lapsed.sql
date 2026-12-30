-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH gone AS MATERIALIZED (
    UPDATE lending.application AS a SET state = 'expired'
    WHERE a.id IN (SELECT b.id FROM lending.application AS b
        WHERE b.borrower = $1 AND b.product_code = $2
            AND b.state IN ('started', 'waiting_documents')
            AND b.expires_at <= transaction_timestamp()
        ORDER BY b.id LIMIT 1)
        AND a.state IN ('started', 'waiting_documents') AND a.expires_at <= transaction_timestamp()
    RETURNING a.id)
SELECT lending.release(g.id) FROM gone AS g
