-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE agents.agent SET state = 'terminating', reason_code = 'not_activated', etag = etag + 1
WHERE row_id IN (SELECT a.row_id FROM agents.agent AS a WHERE a.state IN ('approved', 'training')
    AND a.approved_at < transaction_timestamp() - $1::bigint * interval '1 second'
    ORDER BY a.row_id LIMIT $2)
RETURNING party_id
