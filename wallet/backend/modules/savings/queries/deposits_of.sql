-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT to_jsonb(d)::text FROM savings.deposit AS d
WHERE d.owner_party = $1 AND ($2::uuid IS NULL OR d.id > $2)
ORDER BY d.id
LIMIT $3
