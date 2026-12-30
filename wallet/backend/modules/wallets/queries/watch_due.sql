-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT b.wallet_id FROM wallet.last_balance AS b
WHERE b.read_at < to_timestamp($1::bigint / 1000.0) ORDER BY b.read_at LIMIT $2
