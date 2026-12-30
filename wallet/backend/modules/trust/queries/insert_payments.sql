-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO trust.report_payment (report_id, movement_id, party_id, payer_id, amount, currency,
    made_at, outside, receiver, payee_id, completed_at, wallet_id, receiver_person, first_payment)
SELECT $1, x.movement, $2, $2, x.amount, x.currency, x.made_at, x.outside,
    decode(x.receiver, 'hex'), x.payee, x.completed_at, x.wallet, x.person, x.first
FROM jsonb_to_recordset($3::text::jsonb) AS x(movement uuid, amount bigint, currency text,
    made_at timestamptz, outside boolean, receiver text, payee uuid,
    completed_at timestamptz, wallet uuid, person boolean, first boolean)
ON CONFLICT (movement_id) WHERE live DO NOTHING
