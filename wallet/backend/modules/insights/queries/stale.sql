-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT s.synced_to < transaction_timestamp() - make_interval(secs => $2::integer)
FROM insight.status AS s
WHERE s.party_id = $1 AND s.state IN ('building', 'ready') AND s.synced_to IS NOT NULL LIMIT 1
