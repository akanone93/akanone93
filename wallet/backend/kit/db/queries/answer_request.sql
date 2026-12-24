-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The first answer, written by the transaction that took the key.
UPDATE {module}.kit_requests AS r SET refused = $4, answer = $5
WHERE r.key = $1 AND r.principal = $2 AND r.op = $3 AND r.answer IS NULL
