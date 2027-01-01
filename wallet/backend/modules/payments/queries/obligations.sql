-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT e.id, e.kind FROM (
    SELECT p.id::text AS id, p.created_at,
        CASE WHEN p.state = 'succeeded' THEN 'token_missing' ELSE 'payment_open' END AS kind
    FROM payment.purchase p LEFT JOIN payment.token t ON t.purchase_id = p.id
    WHERE p.party_id = $1 AND (p.state IN ('prepared', 'submitted')
        OR (p.state = 'succeeded' AND p.returns_token AND t.state IS DISTINCT FROM 'ready'))
    UNION ALL
    SELECT o.id::text, o.created_at, 'payment_open'
    FROM payment.program_payment o JOIN payment.program g ON g.mandate_id = o.mandate_id
    WHERE g.party_id = $1 AND o.state IN ('accepted', 'sending')) AS e
ORDER BY e.created_at, e.id
LIMIT $2
