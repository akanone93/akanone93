-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT coalesce(sum(t.amount_minor) FILTER (WHERE t.taken_ms >= $3), 0)::bigint,
    coalesce(sum(t.amount_minor) FILTER (WHERE t.taken_ms >= $3 AND t.outside_card = $2), 0)::bigint,
    coalesce(sum(t.amount_minor) FILTER (WHERE t.outside_card = $2), 0)::bigint,
    min(t.taken_ms) FILTER (WHERE t.outside_card = $2)
FROM cards.topup AS t WHERE t.holder = $1 AND t.state IN ('taking', 'credited') LIMIT 1
