-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE risk.kept SET ends_at = $2
WHERE restriction = $1 AND state = 'kept' AND NOT free_due AND ends_at > transaction_timestamp()
