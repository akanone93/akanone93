-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
UPDATE identity.recovery SET party_id = $2
WHERE id = $1 AND party_id IS NULL AND state = 'proving' AND expires_at > transaction_timestamp()
