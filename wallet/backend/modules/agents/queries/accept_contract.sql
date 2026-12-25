-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE agents.agent SET contract_version = $2, etag = etag + 1,
    contract_accepted_at = date_trunc('milliseconds', transaction_timestamp())
WHERE row_id = $1 AND state IN ('applied', 'checking') RETURNING row_id
