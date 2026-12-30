-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT k.id::text FROM merchants.api_key AS k JOIN merchants.shop AS s ON s.row_id = k.shop_row
WHERE s.id = $1 AND k.revoked_at IS NULL
ORDER BY k.row_id DESC LIMIT 100
