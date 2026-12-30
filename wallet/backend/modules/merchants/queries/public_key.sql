-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT k.public_key FROM merchants.api_key AS k WHERE k.fingerprint = $1 AND k.revoked_at IS NULL
LIMIT 1
