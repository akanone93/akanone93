-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
UPDATE identity.session SET token_no = token_no + 1, last_token_at = transaction_timestamp()
WHERE id = $1 AND state = 'active'
