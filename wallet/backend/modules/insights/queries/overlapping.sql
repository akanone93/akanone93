-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT count(*) FROM insight.budget AS x
WHERE x.party_id = $1 AND x.category = $2 AND x.currency = $3 AND x.state = 'active'
    AND x.id::text <> $4
    AND daterange(coalesce(x.from_date, x.created_on), x.to_date, '[]')
        && daterange($5::text::date, $6::text::date, '[]')
LIMIT 1
