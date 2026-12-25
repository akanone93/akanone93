-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE trust.stop_step SET state = $4, done_at = transaction_timestamp(), sent_at = $5
WHERE party_id = $1 AND stop_no = $2 AND step = $3 AND state = 'repeating' AND live
