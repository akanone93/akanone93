-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT s.id, s.kind, s.movement_id, s.revision, s.amount, s.told_at IS NOT NULL,
    (to_jsonb(d) - 'answers' - 'cause_id' || jsonb_build_object(
    'movement_ms', floor(extract(epoch FROM d.movement_at) * 1000)::bigint,
    'due_ms', floor(extract(epoch FROM coalesce(d.new_due_at, d.due_at)) * 1000)::bigint))::text
FROM support.deception_due AS s JOIN support.dispute AS d ON d.id = s.dispute_id
WHERE s.done_at IS NULL
ORDER BY s.tried_at NULLS FIRST, s.id LIMIT 100
