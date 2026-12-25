-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT EXISTS (SELECT FROM migration.imported AS i
    JOIN migration.switch AS s ON s.party_id = i.target
    WHERE i.run_id = $1 AND i.object_type IN ('person', 'organisation') AND s.state <> 'old_leading')
LIMIT 1
