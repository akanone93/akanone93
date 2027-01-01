-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE payment.program_payment SET state = 'accepted', quote_id = $2
WHERE id = $1 AND state = 'waiting' AND answer_until > transaction_timestamp()
