-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT EXISTS (SELECT 1 FROM market.offer AS o
    WHERE o.movement_type = $1 AND o.amount_currency = $3 AND o.state <> 'ended'
        AND o.ends_at > ($2::text)::timestamptz)
LIMIT 1
