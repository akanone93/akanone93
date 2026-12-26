-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT to_jsonb(p)::text FROM savings.policy AS p
WHERE p.state IN ('buying', 'active') AND ($1::uuid IS NULL OR p.id > $1)
ORDER BY p.id
LIMIT 500
