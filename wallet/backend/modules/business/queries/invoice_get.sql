-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT jsonb_build_object('invoice', business.invoice_json(i), 'creditNotes', coalesce((
        SELECT jsonb_agg(jsonb_strip_nulls(jsonb_build_object('number', c.number,
            'amount', business.money(i.currency, c.amount), 'reasonRef', c.reason_ref))
            ORDER BY c.number)
        FROM business.credit_note c WHERE c.invoice_id = i.id), '[]'::jsonb))::text
FROM business.invoice i WHERE i.account_id = $1 AND i.wallet_id = ANY ($2) AND i.id = $3
LIMIT 1
