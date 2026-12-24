-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT receiver, party, gross, net, paid_to_debt FROM pricing.commission_lines
WHERE movement_id = $1
ORDER BY receiver
LIMIT 1000
