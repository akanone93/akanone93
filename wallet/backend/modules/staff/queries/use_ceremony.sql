-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE staff.ceremony AS c SET used_at = transaction_timestamp()
WHERE c.id = $1 AND c.used_at IS NULL AND c.expires_at > transaction_timestamp()
RETURNING c.challenge, c.browser_key
