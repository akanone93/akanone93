-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO reach.sale (sale_id, product_code, window_code, currency, price_minor)
VALUES ($1, $2, $3, $4, $5) ON CONFLICT (sale_id) DO NOTHING
