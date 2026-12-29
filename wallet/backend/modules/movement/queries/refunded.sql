-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT s.original_id FROM movement.shop_quote AS s
WHERE s.quote_id = $1 AND s.original_id IS NOT NULL
LIMIT 1
