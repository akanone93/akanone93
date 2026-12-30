-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
INSERT INTO identity.web_sign_in (session_id, public_key, thumbprint, code_hash, code_expires_at)
VALUES ($1, $2, $3, $4, transaction_timestamp() + make_interval(secs => $5::integer))
RETURNING code_expires_at
