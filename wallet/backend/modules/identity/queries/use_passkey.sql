-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
UPDATE identity.passkey SET sign_count = $3
WHERE id = $1 AND party_id = $2 AND state = 'active' AND sign_count < $3
RETURNING true
