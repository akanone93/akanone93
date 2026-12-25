-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE trust.choice SET sent_no = CASE WHEN send_no = $2 THEN send_no ELSE sent_no END,
    send_no = CASE WHEN send_no = $2 THEN send_no ELSE send_no + 1 END,
    send_tries = 0, send_next_at = transaction_timestamp()
WHERE party_id = $1
