-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT kind, subject, party, state, assigned_to, proposed_by, result, revision, due_at, way,
    remember, note_ref, evidence
FROM risk.case_file WHERE id = ANY($1) ORDER BY id LIMIT 1 FOR UPDATE
