-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.party_id, c.scopes FROM market.access_code AS c
WHERE c.code_hash = encode(sha256(convert_to($1, 'UTF8')), 'hex') AND c.partner_id = $2
    AND c.used_at IS NULL AND c.expires_at > transaction_timestamp()
LIMIT 1
