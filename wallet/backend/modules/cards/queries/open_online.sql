-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT to_jsonb(o)::text FROM cards.online_approval AS o
WHERE (o.state = 'waiting' AND o.expires_ms <= $1) OR (NOT o.sent AND o.state <> 'waiting')
ORDER BY o.id LIMIT 200
