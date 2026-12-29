-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT jsonb_build_object('id', g.id, 'pot', g.pot_wallet, 'product', g.product_code,
    'currency', g.currency, 'owner', g.owner_party,
    'created', to_char(g.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD'))::text
FROM savings.goal AS g
WHERE g.state <> 'closed' AND g.pot_wallet IS NOT NULL
    AND ($1::uuid IS NULL OR g.id > $1) AND ($2::uuid IS NULL OR g.id = $2)
ORDER BY g.id
LIMIT 500
