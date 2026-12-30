-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT to_jsonb(c)::text FROM cards.card AS c
WHERE c.holder = $1 AND c.state NOT IN ('replaced', 'cancelled', 'expired') ORDER BY c.id LIMIT 200
