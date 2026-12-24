-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
UPDATE identity.access SET state = 'read_only', reason = $2, read_until = $3
WHERE party_id = $1 AND state IN ('open', 'blocked')
