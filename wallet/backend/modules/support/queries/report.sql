-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.category, c.root_cause, c.outcome, count(*), count(c.reopened_at),
    count(c.answered_at),
    coalesce(sum(extract(epoch FROM c.answered_at - c.received_at)), 0)::bigint
FROM support.complaint AS c
WHERE c.received_at >= $1 AND c.received_at < $2
GROUP BY c.category, c.root_cause, c.outcome
ORDER BY c.category, c.root_cause, c.outcome LIMIT 1000
