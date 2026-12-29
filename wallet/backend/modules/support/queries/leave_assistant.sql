-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.conversation AS c SET assistant = false
WHERE c.id = $1 AND c.assistant AND ($2::integer IS NULL OR c.last_seq = $2)
