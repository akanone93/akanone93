-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE agents.agent SET state = 'approved', etag = etag + 1,
    contract_approved_by = string_to_array($2, ','), deposit_minor = $3, deposit_currency = $4,
    approved_at = date_trunc('milliseconds', transaction_timestamp())
WHERE row_id = $1 AND state = 'checking' RETURNING row_id
