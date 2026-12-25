-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT o.id, coalesce(o.coupon_kind, o.benefit)
FROM market.offer AS o
WHERE o.movement_type = $1 AND o.state <> 'ended' AND o.ends_at > ($2::text)::timestamptz
ORDER BY o.id LIMIT 200
