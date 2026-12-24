-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE report.submission SET state = 'overdue'
WHERE state IN ('open', 'prepared', 'approved', 'sending')
    AND due_at < timestamptz 'epoch' + $1::bigint * interval '1 millisecond'
RETURNING id, obligation_code, (extract(epoch FROM due_at) * 1000)::bigint
