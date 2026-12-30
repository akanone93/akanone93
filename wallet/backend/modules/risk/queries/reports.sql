-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT id, case_id, parties, movements, grounds, note_ref, due_at, state, reporting_id,
    prepared_by
FROM risk.suspicion_report
WHERE NOT risk.conflicted($1, parties) AND ($2::text IS NULL OR state = $2)
    AND ($3::uuid IS NULL OR id > $3)
ORDER BY id LIMIT $4
