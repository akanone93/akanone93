-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT k.content_hash = $4, k.answer FROM transfer.request_key k
WHERE k.caller = $1 AND k.operation = $2 AND k.key = $3
LIMIT 1
