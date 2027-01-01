-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO payment.program_payment (id, mandate_id, order_id, merchant_id, amount, currency, until,
    signature, execution, answer_until, state)
VALUES ($1, $2, $3, $4, $5, $6, $7::text::timestamptz, $8, $9,
    transaction_timestamp() + make_interval(secs => $10::bigint),
    CASE WHEN $9::integer IS NULL THEN 'waiting' ELSE 'sending' END)
ON CONFLICT DO NOTHING
RETURNING to_char(answer_until AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"')
