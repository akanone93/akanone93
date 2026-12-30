-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
UPDATE identity.sms_code SET tries = tries + 1,
    used_at = CASE WHEN $2 THEN transaction_timestamp() END
WHERE id = $1
