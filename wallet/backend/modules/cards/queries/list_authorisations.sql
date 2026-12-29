-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT to_jsonb(a)::text FROM cards.authorisation AS a
WHERE a.card_id = $1 AND a.state <> 'deciding' AND a.id < $2::text::uuid
ORDER BY a.id DESC LIMIT $3
