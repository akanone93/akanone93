-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT (SELECT coalesce(sum(l.remaining), 0) FROM market.points_lot AS l
        WHERE l.state = 'open' AND l.expires_at > transaction_timestamp())::bigint,
    (SELECT coalesce(sum(b.value - b.debt_taken), 0) FROM market.benefit AS b
        JOIN market.offer AS o ON o.id = b.offer_id
        WHERE b.state IN ('pending', 'paying') AND o.benefit = 'points')::bigint
LIMIT 1
