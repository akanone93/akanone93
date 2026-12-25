-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT EXISTS (SELECT 1 FROM trust.payment_wait
    WHERE party_id = $1 AND payee = $2
        AND declined_at > transaction_timestamp() - interval '24 hours')
LIMIT 1
