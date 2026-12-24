-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
INSERT INTO identity.attempt (kind, key_hash, window_at)
VALUES ($1, $2, date_trunc('hour', transaction_timestamp()))
ON CONFLICT (kind, key_hash, window_at) DO UPDATE SET count = attempt.count + 1
RETURNING count
