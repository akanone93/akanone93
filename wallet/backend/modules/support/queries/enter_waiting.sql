-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.conversation SET state = 'waiting_staff'
WHERE owner = $1 AND state = 'open'
