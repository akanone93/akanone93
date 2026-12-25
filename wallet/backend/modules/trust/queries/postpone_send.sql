-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE trust.choice SET send_tries = send_tries + 1,
    send_next_at = transaction_timestamp()
        + make_interval(secs => least(300, 5 * power(2, least(send_tries, 6))))
WHERE party_id = $1 AND send_no > sent_no
