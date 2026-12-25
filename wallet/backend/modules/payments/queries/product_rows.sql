-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.id, p.details, p.price, p.currency, p.state FROM payment.product p
WHERE p.biller_id = $1 AND p.state = 'offered'
ORDER BY p.id LIMIT 1000
