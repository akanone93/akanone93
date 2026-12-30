-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO transfer.remit_quote (quote_id, country, method, receiver_ref,
    purpose_code, relation_code, source_of_funds_code, return_rate_rule, received,
    received_currency)
SELECT $1, t ->> 'country', t ->> 'method', t ->> 'ref', t ->> 'purpose', t ->> 'relation',
    t ->> 'funds', t ->> 'rule', (t ->> 'received')::bigint, t ->> 'currency'
FROM (SELECT $2::text::jsonb AS t) AS asked
WHERE NOT EXISTS (SELECT 1 FROM transfer.remit_quote x WHERE x.quote_id = $1)
ON CONFLICT (quote_id) DO NOTHING
