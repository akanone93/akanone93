-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.dispute AS d SET state = 'closed', step_by = 'system', step_reason = 'window'
WHERE d.state = 'decided' AND d.decided_at + d.appeal_window <= transaction_timestamp()
    AND NOT EXISTS (SELECT 1 FROM support.dispute_money AS m WHERE m.dispute_id = d.id
        AND (m.state <> 'done' OR m.confirmed_at IS NULL)
        AND m.act IN ('reversal', 'refund', 'return', 'chargeback', 'adjustment',
                'take_back_result'))
