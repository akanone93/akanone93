-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE risk.case_file SET state = 'waiting', info_until = $2,
    info_allowance = CASE WHEN info_allowance = 0 THEN $3 ELSE info_allowance END,
    revision = revision + 1
WHERE id = $1 AND state IN ('open', 'assigned')
