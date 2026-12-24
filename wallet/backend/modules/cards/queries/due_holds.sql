-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT to_jsonb(a)::text FROM cards.authorisation AS a
WHERE a.state = 'held' AND a.hold_expires_ms <= $1
ORDER BY a.hold_expires_ms, a.id LIMIT 200
