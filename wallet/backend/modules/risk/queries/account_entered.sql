-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE risk.reported_account SET state = 'entered', entry_ref = $2,
    entered_at = transaction_timestamp(), next_at = transaction_timestamp()
WHERE entry_id = $1 AND state = 'due'
