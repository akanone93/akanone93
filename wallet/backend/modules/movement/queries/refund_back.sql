-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT fee_back, tax_back FROM movement.shop_quote WHERE quote_id = $1
