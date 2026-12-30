-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT r.content = sha256(convert_to($4, 'UTF8')), r.answer FROM merchants.request AS r WHERE r.caller = $1 AND r.operation = $2 AND r.key = $3
LIMIT 1
