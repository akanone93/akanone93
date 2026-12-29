-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT t.purchase_id, p.party_id, t.sealed
FROM payment.token t JOIN payment.purchase p ON p.id = t.purchase_id
WHERE t.state = 'ready' AND NOT t.sent AND t.sealed IS NOT NULL
ORDER BY t.ready_at LIMIT $1
