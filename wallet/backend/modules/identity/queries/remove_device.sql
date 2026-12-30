-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
UPDATE identity.device SET state = 'removed', removed_reason = $2, removed_at = transaction_timestamp()
WHERE id = $1 AND state <> 'removed'
