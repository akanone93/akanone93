-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE risk.kept SET free_due = true, case_id = coalesce($2, case_id)
WHERE restriction = $1 AND state <> 'free'
