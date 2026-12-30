-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT to_jsonb(t)::text FROM cards.token AS t WHERE t.card_id = $1
ORDER BY t.token_ref LIMIT 200
