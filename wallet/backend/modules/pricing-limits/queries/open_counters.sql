-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO pricing.counters
    (limit_code, scope, scope_value, measure, currency, period, period_end)
SELECT k.limit_code, k.scope, k.scope_value, k.measure, k.currency, k.period, pricing.at(k.ends)
FROM unnest($1::text[], $2::text[], $3::text[], $4::text[], $5::text[], $6::text[], $7::bigint[])
    AS k (limit_code, scope, scope_value, measure, currency, period, ends)
ORDER BY k.scope_value, k.limit_code, k.scope, k.measure, k.currency, k.period, k.ends
ON CONFLICT ON CONSTRAINT counters_one DO NOTHING
