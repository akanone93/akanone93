-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
UPDATE identity.sms_code SET voided_at = transaction_timestamp()
WHERE session_id = $1 AND purpose = $2 AND used_at IS NULL AND voided_at IS NULL
