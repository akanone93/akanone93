-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT o.level, o.segment, o.tags FROM market.offer AS o
WHERE o.id = $1 AND market.offer_now(o.state, o.starts_at, o.ends_at, o.partner_id) = 'running'
LIMIT 1
