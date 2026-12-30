-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE report.submission SET state = CASE WHEN state = 'overdue' THEN state ELSE 'prepared' END,
    report_id = $2, sha256 = $3, preparer = $4, approver = NULL, attempt = attempt + 1,
    send_ref = NULL, channel = NULL
WHERE id = $1 AND state <> 'submitted' AND state <> 'sending' AND sending_since IS NULL
