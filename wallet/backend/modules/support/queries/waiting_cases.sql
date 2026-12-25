-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT o.id, o.kind, c.id, c.number, c.party_id, c.queue_item, o.priority, o.reason,
    c.due, c.outcome, c.reason_code, s.body, s.authority, s.id
FROM support.case_outbox AS o
JOIN support.complaint AS c ON c.id = o.complaint_id
LEFT JOIN support.case_statement AS s ON s.id = o.statement_id
WHERE o.delivered_at IS NULL ORDER BY o.tried_at NULLS FIRST, o.id LIMIT 100
