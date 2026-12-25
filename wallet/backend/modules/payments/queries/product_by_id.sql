-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.biller_id, p.price, p.currency, p.state FROM payment.product p WHERE p.id = $1 LIMIT 1
