-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT m.id FROM merchants.merchant AS m WHERE m.state IN ('active', 'restricted')
    AND m.id > $1
ORDER BY m.id LIMIT $2
