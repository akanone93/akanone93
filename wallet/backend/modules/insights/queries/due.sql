-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT s.party_id FROM insight.status AS s
WHERE s.party_id > $1 AND s.state IN ('building', 'ready')
    AND (s.synced_to IS NULL
        OR s.synced_to < transaction_timestamp() - make_interval(secs => $2::integer))
ORDER BY s.party_id LIMIT $3
