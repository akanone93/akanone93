-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT state_hash, nonce_hash, challenge, party_id, evidence FROM identity.external_sign_in
WHERE session_id = $1
LIMIT 1
