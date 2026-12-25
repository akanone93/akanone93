-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT coalesce(sum(greatest(a.billing_minor - a.reversed_minor, a.cleared_minor))
        FILTER (WHERE a.day = $3), 0)::bigint,
    coalesce(sum(greatest(a.billing_minor - a.reversed_minor, a.cleared_minor)), 0)::bigint,
    count(*)
FROM cards.authorisation AS a WHERE a.card_id = $1 AND a.month = $2 AND a.state <> 'refused'
LIMIT 1
