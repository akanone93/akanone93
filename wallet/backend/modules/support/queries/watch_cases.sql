-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.id, 'claim' FROM support.complaint AS c
WHERE NOT c.done AND c.assignee IS NULL AND c.claim_alerted_at IS NULL
    AND transaction_timestamp() >= coalesce(c.reopened_at, c.received_at) + (c.due - coalesce(c.reopened_at, c.received_at)) * 0.5
UNION ALL
SELECT c.id, 'late' FROM support.complaint AS c
WHERE NOT c.done AND c.late_alerted_at IS NULL AND c.due > transaction_timestamp()
    AND transaction_timestamp() >= coalesce(c.reopened_at, c.received_at) + (c.due - coalesce(c.reopened_at, c.received_at)) * 0.8
UNION ALL
SELECT c.id, 'overdue' FROM support.complaint AS c
WHERE c.overdue_at IS NOT NULL AND c.overdue_alerted_at IS NULL
LIMIT 300
