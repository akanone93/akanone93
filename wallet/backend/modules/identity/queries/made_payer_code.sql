-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT party_id, purpose, currency, ceiling, receiver_id, nonce, digits, expires_at
FROM identity.payer_code WHERE approval_id = $1 LIMIT 1
