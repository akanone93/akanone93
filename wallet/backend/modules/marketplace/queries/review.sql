-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE market.version SET state = $3, reviewer = $4, second_reviewer = $5, checklist = $6,
    reason_codes = $7
WHERE mini_app_id = $1 AND number = $2 AND state = 'testing'
