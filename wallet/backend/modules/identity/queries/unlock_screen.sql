-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
UPDATE identity.session SET state = 'active', locked_at = NULL,
    last_token_at = transaction_timestamp()
WHERE id = $1 AND state IN ('active', 'locked')
