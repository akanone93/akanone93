-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
UPDATE identity.access SET state = 'open', reason = $2, blocked_by = NULL
WHERE party_id = $1 AND state = 'blocked'
