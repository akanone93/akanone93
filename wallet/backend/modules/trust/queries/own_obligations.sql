-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT r.id FROM trust.fraud_report AS r
WHERE r.party_id = $1 AND (r.state = 'open' OR EXISTS (SELECT 1 FROM trust.kept_amount AS k
    WHERE k.report_id = r.id AND k.state IN ('asked', 'kept')))
ORDER BY r.number LIMIT 100
