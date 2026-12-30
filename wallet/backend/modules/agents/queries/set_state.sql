-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE agents.agent SET state = $3, reason_code = $4, etag = etag + 1
WHERE row_id = $1 AND state = $2 RETURNING row_id
