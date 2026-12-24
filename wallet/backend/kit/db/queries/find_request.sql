-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- What stands under a key.
SELECT r.content, r.refused, r.answer FROM {module}.kit_requests AS r
WHERE r.key = $1 AND r.principal = $2 AND r.op = $3
LIMIT 1
