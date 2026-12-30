-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT to_jsonb(a)::text, a.request_hash = sha256(convert_to($3, 'UTF8'))
FROM cards.authorisation AS a WHERE a.connector = $1 AND a.processor_ref = $2 LIMIT 1
