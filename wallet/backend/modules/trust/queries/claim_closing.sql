-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE trust.fraud_report SET close_check_at = transaction_timestamp() + interval '1 hour'
WHERE id IN (SELECT r.id FROM trust.fraud_report AS r
    WHERE r.state = 'decided' AND r.close_check_at <= transaction_timestamp()
        AND NOT EXISTS (SELECT 1 FROM trust.kept_amount AS k WHERE k.report_id = r.id
            AND k.state IN ('asked', 'kept'))
        AND NOT EXISTS (SELECT 1 FROM trust.report_step AS s WHERE s.report_id = r.id
            AND s.state = 'repeating')
    ORDER BY r.close_check_at LIMIT $1 FOR UPDATE SKIP LOCKED)
RETURNING id
