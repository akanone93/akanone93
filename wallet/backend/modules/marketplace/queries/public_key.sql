-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT k.public_key FROM market.partner_key AS k
WHERE k.fingerprint = $1 AND k.ended_at IS NULL AND k.environment = 'live'
LIMIT 1
