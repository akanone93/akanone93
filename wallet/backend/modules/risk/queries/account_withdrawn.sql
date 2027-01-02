-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE risk.reported_account SET state = 'withdrawn', number_sealed = NULL,
    withdrawn_at = transaction_timestamp(), next_at = transaction_timestamp()
WHERE entry_id = $1 AND state = 'entered' AND withdraw_by IS NOT NULL
