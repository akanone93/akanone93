-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH passed AS (
    UPDATE support.complaint SET state = 'escalated', level = 2,
        overdue_at = transaction_timestamp(), step_by = 'system', step_reason = 'time',
        waiting_since = NULL
    WHERE id IN (SELECT c.id FROM support.complaint AS c
        WHERE NOT c.done AND c.overdue_at IS NULL AND c.due <= transaction_timestamp()
        ORDER BY c.id LIMIT 100 FOR UPDATE SKIP LOCKED)
    RETURNING id, party_id),
queued AS (
    INSERT INTO support.case_outbox (complaint_id, kind, priority, reason)
    SELECT p.id, 'queue', 'critical', 'time' FROM passed AS p)
SELECT p.id, p.party_id FROM passed AS p
