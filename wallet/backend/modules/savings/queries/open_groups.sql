-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT g.id::text FROM savings."group" AS g
WHERE g.state IN ('forming', 'active', 'closing') AND ($1::uuid IS NULL OR g.id > $1)
ORDER BY g.id LIMIT 500
