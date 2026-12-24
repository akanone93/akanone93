-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
UPDATE identity.access SET state = 'blocked', blocked_by = $2, reason = $3 WHERE party_id = $1 AND state = 'open'
