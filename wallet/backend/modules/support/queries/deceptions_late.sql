-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- SUP-095: periods of the law that have passed, and cases for which the law names none.
-- $1: whether the place states `tricked.decideDays`.
WITH open_cases AS (
    SELECT x.refund, x.refund_hours, d.state = 'decided' AS decided, d.due_at,
        d.execution_due_at
    FROM support.deception AS x JOIN support.dispute AS d ON d.id = x.dispute_id
    WHERE d.state <> 'closed' AND (d.state <> 'decided' OR EXISTS (
        SELECT 1 FROM support.dispute_money AS m WHERE m.dispute_id = d.id
            AND m.confirmed_at IS NULL AND m.act IN ('return', 'adjustment'))))
SELECT count(*) FILTER (WHERE CASE WHEN decided THEN execution_due_at ELSE due_at END
        <= transaction_timestamp()),
    count(*) FILTER (WHERE (NOT decided AND NOT $1) OR (refund AND refund_hours IS NULL))
FROM open_cases
LIMIT 1
