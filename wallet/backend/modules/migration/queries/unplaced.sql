-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT i.target FROM migration.imported AS i JOIN migration.run AS r ON r.id = i.run_id
WHERE i.environment = 'live' AND i.object_type IN ('person', 'organisation') AND NOT i.removed
    AND NOT r.rolling_back AND r.state IN ('compared', 'accepted', 'finished')
    AND NOT EXISTS (SELECT FROM migration.member AS m WHERE m.party_id = i.target)
ORDER BY i.target LIMIT $1
