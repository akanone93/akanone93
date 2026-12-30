-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
INSERT INTO identity.session (id, channel, path, expires_at)
VALUES ($1, 'business', 'external', transaction_timestamp() + make_interval(secs => $2::integer))
RETURNING expires_at
