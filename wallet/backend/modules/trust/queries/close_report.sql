-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE trust.fraud_report SET state = 'closed'
WHERE id = $1 AND state = 'decided'
    AND NOT EXISTS (SELECT 1 FROM trust.kept_amount AS k WHERE k.report_id = $1
        AND k.state IN ('asked', 'kept'))
