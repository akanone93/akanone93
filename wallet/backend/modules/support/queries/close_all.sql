-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.conversation SET state = 'closed'
WHERE owner = $1 AND state = 'solved' RETURNING id
