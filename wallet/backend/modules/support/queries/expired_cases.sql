-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.id, c.party_id, c.closed_at FROM support.complaint AS c
WHERE c.state = 'closed' AND c.closed_at < $1 AND ($2::uuid IS NULL OR c.id > $2)
ORDER BY c.id LIMIT $3
