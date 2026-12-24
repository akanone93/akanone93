-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
UPDATE identity.session SET state = 'locked', locked_at = transaction_timestamp()
WHERE id = $1 AND state = 'active'
