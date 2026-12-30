-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT jsonb_build_object('customerNo', c.customer_no, 'balance', jsonb_build_object(
    'currencyCode', c.currency, 'minorUnits', c.balance::text))::text
FROM market.test_customer AS c WHERE c.partner_id = $1 ORDER BY c.customer_no LIMIT 100
