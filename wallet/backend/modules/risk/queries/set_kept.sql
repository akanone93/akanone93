-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE risk.kept SET state = 'kept', amount = $2
WHERE restriction = $1 AND state = 'placing' AND NOT free_due
    AND ends_at > transaction_timestamp()
