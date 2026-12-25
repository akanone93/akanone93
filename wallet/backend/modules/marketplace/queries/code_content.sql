-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.content = encode(sha256(convert_to($3, 'UTF8')), 'hex') FROM market.access_code AS c
WHERE c.party_id = $1 AND c.request_key = $2
LIMIT 1
