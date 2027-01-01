-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.party_id, o.mandate_id, o.order_id, o.merchant_id, o.amount, o.currency,
    to_char(o.until AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'), o.signature, o.execution,
    o.state, o.quote_id, p.source_kind, p.source_id,
    o.answer_until > transaction_timestamp(), p.state = 'active'
FROM payment.program_payment AS o JOIN payment.program AS p ON p.mandate_id = o.mandate_id
WHERE o.id = $1 AND ($2::text IS NULL OR p.party_id = $2) LIMIT 1
