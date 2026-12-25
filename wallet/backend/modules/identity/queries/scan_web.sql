-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
UPDATE identity.web_sign_in SET party_id = $2, device_id = $3, approval_id = $4, number = $5
WHERE session_id = $1 AND party_id IS NULL AND transaction_timestamp() < code_expires_at
RETURNING true
