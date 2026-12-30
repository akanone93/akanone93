-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT receiver, code, account, amount FROM pricing.return_taxes WHERE return_id = $1
ORDER BY receiver, code
LIMIT 1000
