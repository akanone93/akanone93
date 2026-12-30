-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT k.partner_id FROM market.partner_key AS k
WHERE k.fingerprint = $1 AND k.environment = $2 AND k.ended_at IS NULL
LIMIT 1
