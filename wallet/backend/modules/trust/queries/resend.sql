-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE trust.stop_step SET state = 'repeating', done_at = NULL, sent_at = NULL, count = 0,
    next_at = transaction_timestamp()
WHERE party_id = $1 AND live AND step IN ('payments', 'exits')
