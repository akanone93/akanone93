-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.quote_id FROM payment.purchase p
WHERE p.bill_key = $1 AND p.state = 'prepared' AND p.quote_expires_at <= transaction_timestamp()
ORDER BY p.quote_id LIMIT 10
