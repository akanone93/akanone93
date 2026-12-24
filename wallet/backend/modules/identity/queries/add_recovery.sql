-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
INSERT INTO identity.recovery (id, kind, session_id, new_phone, started_by, expires_at)
VALUES ($1, $2, $3, $4, $5, transaction_timestamp() + make_interval(secs => $6::integer))
RETURNING expires_at
