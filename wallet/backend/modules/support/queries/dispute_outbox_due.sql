-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT o.id, o.kind, o.code, o.priority, o.attempts, (to_jsonb(d) - 'answers' - 'cause_id' || jsonb_build_object(
    'movement_ms', floor(extract(epoch FROM d.movement_at) * 1000)::bigint,
    'due_ms', floor(extract(epoch FROM coalesce(d.new_due_at, d.due_at)) * 1000)::bigint,
    'credit_due_ms', floor(extract(epoch FROM d.credit_due_at) * 1000)::bigint,
    'provisional_due_ms', floor(extract(epoch FROM d.provisional_due_at) * 1000)::bigint,
    'other_due_ms', floor(extract(epoch FROM d.other_due_at) * 1000)::bigint))::text
FROM support.dispute_outbox AS o
JOIN support.dispute AS d ON d.id = o.dispute_id
WHERE o.delivered_at IS NULL ORDER BY o.tried_at NULLS FIRST, (o.kind <> 'protect'), o.id LIMIT 100
