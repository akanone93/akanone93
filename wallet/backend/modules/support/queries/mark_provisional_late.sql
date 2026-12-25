-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.dispute AS d SET provisional_alerted_at = transaction_timestamp()
WHERE d.state NOT IN ('decided', 'closed') AND d.provisional_alerted_at IS NULL
    AND d.provisional_due_at <= transaction_timestamp()
    AND NOT EXISTS (SELECT 1 FROM support.dispute_money AS m
        WHERE m.dispute_id = d.id AND m.act = 'provisional_credit' AND m.state = 'done')
