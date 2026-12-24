-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.parties, c.decided_by, CASE WHEN c.state = 'waiting' THEN c.touched_at END,
    c.raised_at, c.result, c.measures, c.note_ref
FROM risk.case_file AS c WHERE c.id = $1 LIMIT 1
