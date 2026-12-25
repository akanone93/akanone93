-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH raised AS (
    UPDATE support.complaint SET late_alerted_at = transaction_timestamp()
    WHERE id = ANY ($1) AND late_alerted_at IS NULL RETURNING id)
INSERT INTO support.case_outbox (complaint_id, kind, priority, reason)
SELECT r.id, 'queue', 'high', 'time_running_out' FROM raised AS r
