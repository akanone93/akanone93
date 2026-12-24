-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE risk.case_file SET revision = revision + 1,
    state = CASE WHEN assigned_to IS NULL THEN 'open' ELSE 'assigned' END
WHERE id = $1 AND state = 'waiting'
