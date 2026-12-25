-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT a.id FROM lending.application AS a
WHERE a.borrower = $1 AND a.product_code = $2
    AND a.state NOT IN ('accepted', 'refused', 'withdrawn', 'expired')
LIMIT 1
