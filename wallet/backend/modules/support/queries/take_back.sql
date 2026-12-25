-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO support.dispute_money (dispute_id, act, round, amount)
SELECT m.dispute_id, CASE m.act WHEN 'provisional_credit' THEN 'take_back_provisional'
        ELSE 'take_back_credit' END, 0, m.amount
FROM support.dispute_money AS m
JOIN support.dispute AS d ON d.id = m.dispute_id
WHERE d.result IS NOT NULL AND m.state = 'done'
    AND m.act IN ('provisional_credit', 'dispute_credit')
    AND d.state IN ('decided', 'closed', 'appealed', 'deciding')
ON CONFLICT DO NOTHING
