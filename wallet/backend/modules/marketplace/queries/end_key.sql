-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE market.partner_key SET ended_at = date_trunc('milliseconds', transaction_timestamp())
WHERE partner_id = $1 AND environment = $2 AND fingerprint = $3 AND ended_at IS NULL
