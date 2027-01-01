-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT o.id, jsonb_strip_nulls(jsonb_build_object('paymentId', o.id, 'mandateId', o.mandate_id,
    'programName', p.name, 'merchantId', o.merchant_id,
    'amount', jsonb_build_object('currencyCode', o.currency, 'minorUnits', o.amount::text),
    'state', 'PAYMENT_PROGRAM_PAYMENT_STATE_' || upper(o.state), 'reason', o.reason,
    'answerUntil', CASE WHEN o.state = 'waiting' THEN
        to_char(o.answer_until AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"') END,
    'askedAt', to_char(o.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"')))::text
FROM payment.program_payment AS o JOIN payment.program AS p ON p.mandate_id = o.mandate_id
WHERE p.party_id = $1 AND ($2::text IS NULL OR o.mandate_id = $2)
    AND ($3::uuid IS NULL OR o.id = $3)
    AND ($4::uuid IS NULL OR (o.created_at, o.id) <
        (SELECT q.created_at, q.id FROM payment.program_payment AS q WHERE q.id = $4))
ORDER BY o.created_at DESC, o.id DESC LIMIT $5
