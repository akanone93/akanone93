-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE market.mini_app SET stoppers = '{}', stop_reason = NULL, resumed_by = $2,
    resumed_second = $3, resumed_at = date_trunc('milliseconds', transaction_timestamp())
WHERE id = $1
