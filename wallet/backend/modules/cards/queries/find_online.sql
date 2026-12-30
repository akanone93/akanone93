-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT to_jsonb(o)::text, o.content = sha256(convert_to($3, 'UTF8'))
FROM cards.online_approval AS o WHERE o.connector = $1 AND o.approval_ref = $2 LIMIT 1
