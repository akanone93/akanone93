-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
INSERT INTO identity.challenge (number_hash, session_id, expires_at)
VALUES ($1, $2, transaction_timestamp() + make_interval(secs => $3::integer))
RETURNING expires_at
