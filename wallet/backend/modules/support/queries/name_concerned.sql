-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.complaint
SET about_staff = $3, step_by = $2,
    assignee = CASE WHEN assignee = $3 THEN NULL ELSE assignee END
WHERE id = $1 AND about_staff IS NULL AND state NOT IN ('answered', 'closed')
    AND answered_by IS DISTINCT FROM $3
