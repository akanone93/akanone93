-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE report.submission SET state = 'submitted', receipt_ref = $2,
    submitted_at = timestamptz 'epoch' + $3::bigint * interval '1 millisecond'
WHERE id = $1 AND sending_since IS NOT NULL AND state IN ('sending', 'overdue')
