-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE report.submission SET state = CASE WHEN state = 'overdue' THEN state ELSE 'approved' END,
    sending_since = NULL
WHERE id = $1 AND sending_since IS NOT NULL AND state IN ('sending', 'overdue')
