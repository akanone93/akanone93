-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT to_jsonb(t)::text FROM cards.token AS t
WHERE t.connector = $1 AND t.token_ref = $2 LIMIT 1
