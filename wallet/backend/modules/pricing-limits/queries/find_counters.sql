-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT k.place, c.id
FROM unnest($1::text[], $2::text[], $3::text[], $4::text[], $5::text[], $6::text[], $7::bigint[])
    WITH ORDINALITY AS k (limit_code, scope, scope_value, measure, currency, period, ends, place)
JOIN pricing.counters AS c ON c.scope_value = k.scope_value AND c.limit_code = k.limit_code
    AND c.scope = k.scope AND c.measure = k.measure AND c.currency = k.currency
    AND c.period = k.period AND c.period_end = pricing.at(k.ends)
ORDER BY k.place
LIMIT 1000
