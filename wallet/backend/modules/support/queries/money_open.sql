-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT m.act, m.round, m.amount, m.asked_by,
    CASE WHEN m.act IN ('take_back_provisional', 'take_back_credit') THEN (SELECT c.movement_id FROM support.dispute_money AS c
        WHERE c.dispute_id = m.dispute_id AND c.act = CASE m.act WHEN 'take_back_provisional'
            THEN 'provisional_credit' ELSE 'dispute_credit' END AND c.round = 0)
        WHEN m.act = 'take_back_result' THEN (SELECT c.movement_id FROM support.dispute_money AS c
        WHERE c.dispute_id = m.dispute_id AND c.state = 'done'
            AND c.act IN ('reversal', 'refund', 'return', 'chargeback', 'adjustment')
        ORDER BY c.round DESC LIMIT 1) END,
    m.told_at IS NOT NULL, (to_jsonb(d) - 'answers' - 'cause_id' || jsonb_build_object(
    'movement_ms', floor(extract(epoch FROM d.movement_at) * 1000)::bigint,
    'due_ms', floor(extract(epoch FROM coalesce(d.new_due_at, d.due_at)) * 1000)::bigint,
    'credit_due_ms', floor(extract(epoch FROM d.credit_due_at) * 1000)::bigint,
    'provisional_due_ms', floor(extract(epoch FROM d.provisional_due_at) * 1000)::bigint,
    'other_due_ms', floor(extract(epoch FROM d.other_due_at) * 1000)::bigint))::text
FROM support.dispute_money AS m
JOIN support.dispute AS d ON d.id = m.dispute_id
WHERE m.state = 'asked' OR (m.state = 'done' AND m.confirmed_at IS NULL)
ORDER BY m.tried_at NULLS FIRST, m.asked_at LIMIT 100
