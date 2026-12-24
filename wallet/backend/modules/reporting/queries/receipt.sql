-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE report.submission SET state = 'submitted', receipt_ref = $2
WHERE id = $1 AND sending_since IS NOT NULL AND state IN ('sending', 'overdue')
