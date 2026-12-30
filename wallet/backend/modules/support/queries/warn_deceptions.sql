-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH near AS (
    SELECT x.dispute_id, d.state IN ('decided', 'closed') AS decided,
        CASE WHEN transaction_timestamp() >= s.begun + (s.ends - s.begun) * 0.8 THEN 2
            WHEN transaction_timestamp() >= s.begun + (s.ends - s.begun) * 0.5 THEN 1
            ELSE 0 END AS level
    FROM support.deception AS x JOIN support.dispute AS d ON d.id = x.dispute_id
    CROSS JOIN LATERAL (SELECT
        CASE WHEN d.state = 'decided' THEN d.decided_at ELSE d.opened_at END AS begun,
        CASE WHEN d.state = 'decided' THEN d.execution_due_at ELSE d.due_at END AS ends) AS s
    WHERE d.state <> 'closed' AND (d.state <> 'decided' OR EXISTS (
        SELECT 1 FROM support.dispute_money AS m WHERE m.dispute_id = d.id
            AND m.confirmed_at IS NULL AND m.act IN ('return', 'adjustment')))),
warned AS (
    UPDATE support.deception AS x
    SET decide_warned = CASE WHEN n.decided THEN x.decide_warned ELSE n.level END,
        refund_warned = CASE WHEN n.decided THEN n.level ELSE x.refund_warned END
    FROM near AS n
    WHERE n.dispute_id = x.dispute_id
        AND n.level > CASE WHEN n.decided THEN x.refund_warned ELSE x.decide_warned END
    RETURNING n.dispute_id, n.decided, n.level)
INSERT INTO support.dispute_outbox (dispute_id, kind, code, priority)
SELECT w.dispute_id, 'queue', CASE WHEN w.decided THEN 'refund_' ELSE 'decision_' END
    || CASE w.level WHEN 1 THEN 'half' ELSE 'near' END,
    CASE w.level WHEN 1 THEN 'high' ELSE 'critical' END
FROM warned AS w
