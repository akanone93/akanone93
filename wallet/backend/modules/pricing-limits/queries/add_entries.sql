-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO pricing.entries
    (movement_id, counter_id, amount, maximum, balance, receiver, frees, at)
SELECT $1, k.counter_id, k.amount, k.maximum, k.balance, k.receiver, k.frees, pricing.at($8)
FROM unnest($2::uuid[], $3::bigint[], $4::bigint[], $5::bigint[], $6::text[], $7::boolean[])
    AS k (counter_id, amount, maximum, balance, receiver, frees)
ORDER BY k.counter_id
