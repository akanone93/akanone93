-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT w.staff FROM support.worked AS w
WHERE w.conversation_id = $1 AND w.staff = $2 LIMIT 1
