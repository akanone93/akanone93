-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT t.purchase_id, p.party_id
FROM payment.token t JOIN payment.purchase p ON p.id = t.purchase_id
WHERE t.state = 'missing' AND NOT t.told
ORDER BY t.purchase_id LIMIT $1
