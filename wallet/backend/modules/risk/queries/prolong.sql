-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE risk.kept SET ends_at = $2, case_id = $3, first_staff = $4, second_staff = $5
WHERE restriction = $1 AND state = 'kept' AND NOT free_due
    AND ends_at > transaction_timestamp()
