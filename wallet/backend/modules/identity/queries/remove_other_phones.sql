-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
UPDATE identity.device SET state = 'removed', removed_reason = 'recovery',
    removed_at = transaction_timestamp()
WHERE party_id = $1 AND state <> 'removed' AND id <> $2
