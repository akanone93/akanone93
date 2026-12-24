-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT side FROM wallet.restriction WHERE wallet_id = $1 AND state = 'active'
AND starts_at <= clock_timestamp() AND (ends_at IS NULL OR ends_at > clock_timestamp())
LIMIT 1000
