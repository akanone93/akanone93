-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT first_payment, wait_seconds, pending_first, pending_wait, pending_from, send_no, sent_no
FROM trust.choice WHERE party_id = $1
LIMIT 1
