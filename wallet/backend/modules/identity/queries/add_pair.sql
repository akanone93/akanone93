-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
INSERT INTO identity.attempt_pair (phone_hash, number_hash, window_at)
VALUES ($1, $2, date_trunc('hour', transaction_timestamp()))
ON CONFLICT DO NOTHING
RETURNING window_at
