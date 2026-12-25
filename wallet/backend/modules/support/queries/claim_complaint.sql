-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.complaint
SET assignee = $2, step_by = $2,
    state = CASE WHEN state IN ('received', 'reopened') THEN 'checking' ELSE state END
WHERE id = $1 AND state NOT IN ('answered', 'closed')
    AND (assignee IS NULL OR assignee = $2)
