-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT h.movement_id FROM wallet.remote_hold AS h
WHERE h.state = 'active' AND h.expires_at < to_timestamp($1::bigint / 1000.0)
ORDER BY h.expires_at LIMIT $2
