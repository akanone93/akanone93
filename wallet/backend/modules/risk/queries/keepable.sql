-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT m.amount FROM risk.completed AS m
WHERE m.movement = $1 AND m.source = $2 AND m.destination = $3 AND m.currency = $5
    AND m.completed_at > transaction_timestamp() - $4::int * interval '1 second'
    AND m.noted_at > transaction_timestamp() - $4::int * interval '1 second'
    AND NOT EXISTS (SELECT 1 FROM risk.completed AS o WHERE o.source = $2
        AND o.destination = $3 AND o.movement <> $1
        AND (o.completed_at IS NULL OR o.completed_at <= m.completed_at))
    AND (SELECT count(*) FROM risk.kept AS k WHERE k.reporter = $2
        AND k.at > transaction_timestamp() - interval '90 days') <= $6
    AND NOT EXISTS (SELECT 1 FROM risk.case_file AS c WHERE c.subject = $7
        AND c.kind = 'customer_report' AND c.state = 'decided' AND c.result <> 'confirmed')
LIMIT 1
