-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT i.id, NULL::integer, i.account_id, a.party_id, business.invoice_json(i)::text
FROM business.invoice i JOIN business.account a ON a.id = i.account_id
WHERE i.registration IN ('late', 'waiting') AND i.number IS NOT NULL AND i.state <> 'draft'
UNION ALL
SELECT c.invoice_id, c.number, c.account_id, a.party_id,
    jsonb_build_object('number', c.number, 'series', c.series, 'invoiceId', c.invoice_id,
        'amount', c.amount::text)::text
FROM business.credit_note c JOIN business.account a ON a.id = c.account_id
WHERE c.registration IN ('late', 'waiting')
LIMIT 100
