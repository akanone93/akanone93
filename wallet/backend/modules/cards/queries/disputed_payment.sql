-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT to_jsonb(a)::text FROM cards.authorisation AS a
WHERE a.card_id = $1 AND a.movement_id = $2 ORDER BY a.state <> 'cleared', a.id LIMIT 1
