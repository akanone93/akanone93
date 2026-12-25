-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT s.product_code, s.currency, s.price_minor FROM reach.sale AS s WHERE s.sale_id = $1 LIMIT 1
