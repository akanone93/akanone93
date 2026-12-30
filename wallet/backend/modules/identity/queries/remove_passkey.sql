-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
UPDATE identity.passkey SET state = 'removed', removed_at = transaction_timestamp()
WHERE id = $1 AND party_id = $2 AND state = 'active'
