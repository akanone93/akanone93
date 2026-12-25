-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE market.mini_app SET resumed_at = date_trunc('milliseconds', transaction_timestamp())
WHERE id = $1
