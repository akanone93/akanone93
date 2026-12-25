-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH late AS (
    UPDATE support.dispute AS d SET execution_raised_at = transaction_timestamp()
    WHERE d.state = 'decided' AND d.execution_raised_at IS NULL
        AND d.execution_due_at <= transaction_timestamp()
        AND EXISTS (SELECT 1 FROM support.dispute_money AS m WHERE m.dispute_id = d.id
            AND m.confirmed_at IS NULL
            AND m.act IN ('reversal', 'refund', 'return', 'chargeback', 'adjustment',
                'take_back_result'))
    RETURNING d.id)
INSERT INTO support.dispute_outbox (dispute_id, kind, code, priority)
SELECT l.id, v.kind, v.code, 'high' FROM late AS l
CROSS JOIN (VALUES ('queue', 'execution_late'), ('tell', 'payment_delayed')) AS v (kind, code)
