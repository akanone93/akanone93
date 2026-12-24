-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE report.submission SET state = CASE WHEN state = 'overdue' THEN state ELSE 'approved' END,
    approver = $2
WHERE id = $1 AND state IN ('prepared', 'overdue') AND approver IS NULL AND report_id IS NOT NULL
