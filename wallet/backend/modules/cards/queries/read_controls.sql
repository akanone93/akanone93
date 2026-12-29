-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.limit_payment, c.limit_day, c.limit_month, c.settings, c.version
FROM cards.control AS c WHERE c.card_id = $1
LIMIT 1
