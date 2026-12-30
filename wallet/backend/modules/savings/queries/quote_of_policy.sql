-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT to_jsonb(q)::text FROM savings.policy AS p
JOIN savings.quote AS q ON q.id = p.quote_id
WHERE p.id = $1
LIMIT 1
