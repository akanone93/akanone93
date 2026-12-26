-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO insight.recurring (party_id, consent_no, receiver_key, currency, every, account_id,
    usual_amount, last_date, next_date, state)
SELECT $1, $2, $3, $4, $5, $6, $7, $8::text::date, $9::text::date, 'detected'
WHERE (SELECT count(*) FROM insight.recurring AS r WHERE r.party_id = $1) < 200
ON CONFLICT (party_id, receiver_key, currency, every) DO NOTHING
RETURNING id::text
