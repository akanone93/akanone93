-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.dispute AS d SET state = 'appealed', step_by = $2, step_reason = $3
WHERE d.id = $1 AND d.state = 'decided'
    AND d.decided_at + d.appeal_window > transaction_timestamp()
    AND NOT EXISTS (SELECT 1 FROM support.case_step AS s
        WHERE s.subject_id = d.id AND s.step = 'appealed' AND s.reason = $3)
