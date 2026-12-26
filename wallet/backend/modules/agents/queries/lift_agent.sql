-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE agents.agent SET state = 'active', reason_code = NULL, etag = etag + 1,
    lifted_by = string_to_array($2, ',')
WHERE row_id = $1 AND state = 'suspended' RETURNING row_id
