-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.party_id, p.fee_code, p.limit_payment
FROM market.partner AS p WHERE p.id = $1
LIMIT 1
