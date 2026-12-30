-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT id, case_id, parties, movements, grounds, note_ref, due_at, state, reporting_id,
    prepared_by
FROM risk.suspicion_report WHERE id = $1 AND NOT risk.conflicted($2, parties) LIMIT 1
