-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT h.state, h.wallet_id, h.provider_hold_ref, (extract(epoch FROM h.expires_at) * 1000)::bigint,
    h.amount, h.currency, h.told_at IS NOT NULL
FROM wallet.remote_hold AS h WHERE h.movement_id = $1
LIMIT 1
