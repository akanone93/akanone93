-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT accounts.shown(l)::text FROM accounts.link AS l WHERE l.party_id = $1 AND l.status <> 'removed' ORDER BY l.position, l.id LIMIT 1000
