-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE staff.session SET last_seen_at = date_trunc('milliseconds', transaction_timestamp())
WHERE id = $1 AND ended_at IS NULL
