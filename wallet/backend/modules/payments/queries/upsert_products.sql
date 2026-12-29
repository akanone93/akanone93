-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO payment.product (id, biller_id, version, details, price, currency, state)
SELECT g.id, b.id, $2, g.details, g.price, g.currency, 'offered'
FROM jsonb_to_recordset($1::text::jsonb) AS g(id text, source text, external_code text,
    details text, price bigint, currency text)
JOIN payment.biller b ON b.source = g.source AND b.external_code = g.external_code
ON CONFLICT (id) DO UPDATE SET version = EXCLUDED.version, details = EXCLUDED.details,
    price = EXCLUDED.price, currency = EXCLUDED.currency, state = 'offered'
