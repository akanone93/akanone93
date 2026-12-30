-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
UPDATE identity.payer_code
SET state = CASE WHEN transaction_timestamp() < expires_at THEN 'ended' ELSE 'expired' END
WHERE party_id = $1 AND state = 'active'
