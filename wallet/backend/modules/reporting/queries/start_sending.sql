-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE report.submission SET state = CASE WHEN state = 'overdue' THEN state ELSE 'sending' END,
    sending_since = timestamptz 'epoch' + $2::bigint * interval '1 millisecond',
    channel = $3, send_ref = $4, late_reason = coalesce($5, late_reason)
WHERE id = $1 AND state IN ('approved', 'overdue') AND approver IS NOT NULL
    AND sending_since IS NULL
