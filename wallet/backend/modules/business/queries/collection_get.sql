-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH found AS (SELECT c AS item, c.id, c.currency FROM business.collection c
    WHERE c.account_id = $1 AND c.wallet_id = ANY ($2) AND c.id::text = $3),
page AS (SELECT l.line, l.payer_ref, l.amount, l.reference, l.paid, f.currency
    FROM found f JOIN business.line l ON l.collection_id = f.id
    WHERE NOT l.removed AND l.line > coalesce($4::text::integer, 0)
    ORDER BY l.line LIMIT 101),
shown AS (SELECT line, payer_ref, amount, reference, paid, currency FROM page
    ORDER BY line LIMIT 100)
SELECT jsonb_strip_nulls(jsonb_build_object('collection', business.collection_json(f.item),
    'payers', coalesce((SELECT jsonb_agg(jsonb_build_object('line', s.line, 'payerRef',
        s.payer_ref, 'amount', business.money(s.currency, s.amount), 'reference', s.reference,
        'paid', business.money(s.currency, s.paid)) ORDER BY s.line) FROM shown s), '[]'::jsonb),
    'nextPageToken', CASE WHEN (SELECT count(*) FROM page) > 100
        THEN (SELECT max(line) FROM shown)::text END))::text
FROM found f
