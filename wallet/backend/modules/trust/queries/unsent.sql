-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT party_id FROM trust.choice
WHERE send_no > sent_no AND send_next_at <= transaction_timestamp()
ORDER BY send_tries, send_next_at LIMIT $1
