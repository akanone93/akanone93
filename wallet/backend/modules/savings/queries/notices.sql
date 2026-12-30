-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT jsonb_build_object('product', n.product_code, 'version', n.version,
    'on', n.informed_on)::text
FROM savings.rate_notice AS n
ORDER BY n.product_code, n.version
LIMIT 10000
