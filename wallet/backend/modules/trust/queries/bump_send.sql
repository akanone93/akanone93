-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE trust.choice SET send_no = send_no + 1, send_tries = 0, send_next_at = transaction_timestamp()
WHERE party_id = ANY($1)
