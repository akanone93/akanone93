-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT (to_jsonb(o) || jsonb_build_object('currency', g.currency, 'pot', g.pot_wallet))::text
FROM savings.interest_posting AS o JOIN savings.goal AS g ON g.id = o.subject_id
WHERE o.state = 'claimed' AND ($1::uuid IS NULL OR o.subject_id = $1)
ORDER BY o.created_at
LIMIT 500
