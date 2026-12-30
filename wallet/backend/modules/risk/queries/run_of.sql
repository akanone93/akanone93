-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT content_hash, state, ready_at, ready_at <= transaction_timestamp()
FROM risk.silent_run WHERE version_id = $1
LIMIT 1
