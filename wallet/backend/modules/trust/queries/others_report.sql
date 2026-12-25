-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT EXISTS (SELECT 1 FROM trust.report_payment AS mine
    JOIN trust.report_payment AS other ON other.receiver = mine.receiver AND other.live
        AND other.party_id <> mine.party_id
    JOIN trust.fraud_report AS o ON o.id = other.report_id AND (o.state = 'open'
        OR o.created_at > transaction_timestamp() - interval '7 days')
    WHERE mine.report_id = $1)
LIMIT 1
