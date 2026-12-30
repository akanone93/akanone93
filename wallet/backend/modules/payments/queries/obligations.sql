-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.id::text, CASE WHEN p.state = 'succeeded' THEN 'token_missing' ELSE 'payment_open' END
FROM payment.purchase p LEFT JOIN payment.token t ON t.purchase_id = p.id
WHERE p.party_id = $1 AND (p.state IN ('prepared', 'submitted')
    OR (p.state = 'succeeded' AND p.returns_token AND t.state IS DISTINCT FROM 'ready'))
ORDER BY p.created_at, p.id
LIMIT $2
