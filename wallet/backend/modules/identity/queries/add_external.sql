-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
INSERT INTO identity.external_sign_in (session_id, state_hash, nonce_hash, challenge)
VALUES ($1, $2, $3, $4)
