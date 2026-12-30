-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT s.version_id, s.content_hash FROM risk.silent_run AS s
WHERE s.state = 'running' AND NOT s.delivered AND s.ready_at <= transaction_timestamp()
ORDER BY s.version_id LIMIT $1
