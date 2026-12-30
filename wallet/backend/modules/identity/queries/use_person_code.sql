-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
UPDATE identity.person_code SET used_at = transaction_timestamp()
WHERE recovery_id = $1 AND used_at IS NULL AND expires_at > transaction_timestamp()
RETURNING recovery_id
