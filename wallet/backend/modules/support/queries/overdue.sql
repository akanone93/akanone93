-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT (to_jsonb(d) - 'answers' - 'cause_id' || jsonb_build_object(
    'movement_ms', floor(extract(epoch FROM d.movement_at) * 1000)::bigint,
    'due_ms', floor(extract(epoch FROM coalesce(d.new_due_at, d.due_at)) * 1000)::bigint,
    'credit_due_ms', floor(extract(epoch FROM d.credit_due_at) * 1000)::bigint,
    'provisional_due_ms', floor(extract(epoch FROM d.provisional_due_at) * 1000)::bigint,
    'other_due_ms', floor(extract(epoch FROM d.other_due_at) * 1000)::bigint))::text
FROM support.dispute AS d
WHERE d.state NOT IN ('decided', 'closed') AND d.overdue_at IS NULL
    AND d.due_at <= transaction_timestamp()
ORDER BY d.due_at LIMIT 100
