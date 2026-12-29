-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE payment.purchase
SET next_ask_at = transaction_timestamp() + make_interval(secs => $2::bigint)
WHERE id = $1 AND state = 'succeeded'
