-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE risk.case_file SET state = $2, assigned_to = $3, proposed_by = $4, decided_by = $5,
    result = $6, reason_code = $7, note_ref = $8, evidence = $9, way = $10, remember = $11,
    measures = $12, release_limit = $13, revision = revision + 1
WHERE id = $1
