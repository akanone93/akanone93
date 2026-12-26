-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT to_jsonb(p)::text FROM savings.policy AS p
WHERE p.holder_party = $1 AND ($2::uuid IS NULL OR p.id > $2)
ORDER BY p.id
LIMIT $3
