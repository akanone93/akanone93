-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT coalesce(sum(t.total), 0)::bigint, coalesce(sum(t.corrected), 0)::bigint
FROM insight.status AS s
JOIN insight.tally AS t ON t.party_id = s.party_id
WHERE s.state IN ('building', 'ready')
LIMIT 1
