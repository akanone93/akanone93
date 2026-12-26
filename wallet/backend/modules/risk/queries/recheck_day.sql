-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH day AS (
    SELECT id, subject, decision, record, facts, rules, amount, payee,
        (extract(epoch FROM at) * 1000)::bigint AS millis
    FROM risk.decision
    WHERE at >= $1::text::timestamptz AND at < $1::text::timestamptz + interval '24 hours'
)
SELECT id, subject, decision, record, facts, rules, amount, payee, millis FROM day
ORDER BY sha256($2::bytea || uuid_send(id))
LIMIT (SELECT ceil(count(*) * $3::bigint / 1000000.0) FROM day)
