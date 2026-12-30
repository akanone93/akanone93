-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT d.id, d.party_id, d.closed_at FROM support.dispute AS d
WHERE d.state = 'closed' AND d.closed_at < $1 AND ($2::uuid IS NULL OR d.id > $2)
ORDER BY d.id LIMIT $3
